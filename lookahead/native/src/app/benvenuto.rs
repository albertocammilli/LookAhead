//! Benvenuto del primo avvio (`ui/benvenuto.slint`): alla prima apertura senza solve guida
//! in due passi: prima chiede se l'utente ha già un backup di Look Ahead da ripristinare, poi
//! propone di creare un account per salvare e sincronizzare i dati nel cloud. Si mostra una
//! volta sola (`onboarding_done`), subito dopo l'animazione d'avvio.

use std::time::Duration;

use serde_json::Value;
use slint::{ComponentHandle, TimerMode};

use super::App;
use crate::i18n::{tr, trf};
use crate::{Account, Benvenuto, Dati, Gara, Imp, Obiettivi, Ripro, Trainer, testi};

#[derive(Default)]
pub(super) struct StatoBenvenuto {
    /// Va mostrato al termine dell'avvio (prima apertura senza solve).
    pendente: bool,
    timer: slint::Timer,
}

impl App {
    /// Aggiorna i testi e la lingua del globale `Benvenuto`.
    pub fn benvenuto_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let b = ui.global::<Benvenuto>();
        b.set_lingua(if lang == la_core::model::Lang::It { "it" } else { "en" }.into());
        b.set_t_titolo(testi::t(lang, "Benvenuto in Look Ahead", "Welcome to Look Ahead").into());
        b.set_t_backup_titolo(testi::t(lang, "Hai già un backup?", "Do you already have a backup?").into());
        b.set_t_backup_corpo(
            testi::t(
                lang,
                "Se hai un file di backup di Look Ahead (anche della versione precedente) puoi ripristinarlo subito per ritrovare sessioni, tempi, impostazioni, obiettivi, gare e profilo.",
                "If you have a Look Ahead backup file (including from the previous version), you can restore it right away to bring back your sessions, solves, settings, goals, competitions and profile.",
            )
            .into(),
        );
        b.set_t_backup_nota(
            testi::t(
                lang,
                "Potrai ripristinare un backup o importare da csTimer anche più avanti da Impostazioni → Generali e dati.",
                "You can also restore a backup or import from csTimer later from Settings → General and data.",
            )
            .into(),
        );
        b.set_t_ripristina(testi::t(lang, "Sì, ripristina backup…", "Yes, restore backup…").into());
        b.set_t_continua(testi::t(lang, "No, continua", "No, continue").into());
        b.set_t_account_titolo(testi::t(lang, "Vuoi creare un account?", "Would you like to create an account?").into());
        b.set_t_account_corpo(
            testi::t(
                lang,
                "Un account ti permette di salvare i tuoi dati nel cloud e sincronizzare sessioni, tempi, impostazioni, obiettivi, gare e profilo su tutti i tuoi dispositivi.",
                "An account lets you save your data in the cloud and sync your sessions, solves, settings, goals, competitions and profile across all your devices.",
            )
            .into(),
        );
        b.set_t_account_nota(
            testi::t(
                lang,
                "L'account è facoltativo: i tuoi dati restano sempre salvati anche su questo dispositivo. Puoi crearlo quando vuoi da Impostazioni → Account.",
                "An account is optional: your data always stays saved locally on this device too. You can create one anytime from Settings → Account.",
            )
            .into(),
        );
        b.set_t_crea_account(testi::t(lang, "Crea un account", "Create an account").into());
        b.set_t_piu_tardi(testi::t(lang, "Più tardi", "Maybe later").into());
        b.set_t_chiudi(testi::t(lang, "Chiudi", "Close").into());
    }

    /// Vero finché il benvenuto deve ancora aprirsi al termine dell'avvio.
    pub(super) fn benvenuto_in_attesa(&self) -> bool {
        self.benvenuto.borrow().pendente
    }

    /// Segna se alla fine dell'avvio va aperto il benvenuto (`boot.welcome`). Se l'utente ha già
    /// delle solve ma `onboarding_done` era rimasto falso, lo chiude in silenzio.
    pub fn benvenuto_imposta(&self, mostra: bool) {
        if mostra {
            self.benvenuto.borrow_mut().pendente = true;
        } else if !self.core.borrow().settings().bool("onboarding_done") {
            let _ = self.core.borrow_mut().set_setting("onboarding_done", Value::Bool(true));
        }
    }

    /// Programma l'apertura del benvenuto (220 ms dopo l'intro, o 380 ms senza intro).
    pub fn benvenuto_programma(&self, dopo_intro: bool) {
        let st = self.benvenuto.borrow();
        if !st.pendente {
            return;
        }
        let ritardo = if dopo_intro { 220 } else { 380 };
        let me = self.me.clone();
        st.timer.start(TimerMode::SingleShot, Duration::from_millis(ritardo), move || {
            if let Some(app) = me.upgrade() {
                app.benvenuto_apri_se_libero();
            }
        });
    }

    fn benvenuto_apri_se_libero(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if !self.benvenuto.borrow().pendente {
            return;
        }
        // non interrompere mai una solve, una gara o un'altra finestra già aperta
        if self.occupato()
            || self.gara_attiva()
            || ui.global::<Dati>().get_domanda().aperta
            || ui.global::<Imp>().get_aperta()
            || ui.global::<Gara>().get_aperta()
            || ui.global::<Obiettivi>().get_aperta()
            || ui.global::<Ripro>().get_aperta()
            || ui.global::<Trainer>().get_aperta()
        {
            return;
        }
        self.benvenuto.borrow_mut().pendente = false;
        self.benvenuto_testi();
        let b = ui.global::<Benvenuto>();
        b.set_passo(0);
        b.set_errore(Default::default());
        b.set_nota_ripristino(Default::default());
        b.set_aperta(true);
        ui.invoke_apri_benvenuto();
    }

    /// Apre subito la finestra di benvenuto (per le schermate senza finestra in `foto.rs`).
    /// `arg`: `""` = passo 1; `"account"` = passo 2; `"account-ok"` = passo 2 con conferma backup;
    /// qualsiasi altro testo = passo 1 con quel messaggio d'errore.
    pub fn benvenuto_apri_subito(&self, arg: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.benvenuto.borrow_mut().pendente = false;
        self.benvenuto_testi();
        let b = ui.global::<Benvenuto>();
        match arg {
            "account" => {
                b.set_passo(1);
                b.set_errore(Default::default());
                b.set_nota_ripristino(Default::default());
            }
            "account-ok" => {
                b.set_passo(1);
                b.set_errore(Default::default());
                b.set_nota_ripristino(trf(self.lang.get(), "backupRestored", &["4", "128"]).into());
            }
            errore => {
                b.set_passo(0);
                b.set_errore(errore.into());
                b.set_nota_ripristino(Default::default());
            }
        }
        b.set_aperta(true);
        ui.invoke_apri_benvenuto();
    }

    /// Passo 1 → Passo 2 ("No, continua"): chiede se l'utente vuole creare un account.
    pub fn benvenuto_avanti(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.global::<Account>().get_connesso() {
            self.benvenuto_chiudi();
            return;
        }
        let b = ui.global::<Benvenuto>();
        b.set_errore(Default::default());
        b.set_passo(1);
    }

    /// "Crea un account": chiude il benvenuto, segna visto e apre Impostazioni → Account sulla
    /// scheda di registrazione.
    pub fn benvenuto_crea_account(&self) {
        self.benvenuto_chiudi_interno();
        let _ = self.core.borrow_mut().set_setting("onboarding_done", Value::Bool(true));
        self.account_vai("registrati");
        self.apri_impostazioni_su("account");
    }

    /// "Più tardi" (o Esc / × / clic fuori): segna visto il benvenuto e torna al timer.
    pub fn benvenuto_chiudi(&self) {
        self.benvenuto_chiudi_interno();
        let _ = self.core.borrow_mut().set_setting("onboarding_done", Value::Bool(true));
        if let Some(ui) = self.ui.upgrade() {
            ui.invoke_riprendi_tasti();
        }
        self.aggiornamenti_programma_popup(150);
    }

    /// Cambia lingua direttamente dal benvenuto e aggiorna subito l'intera interfaccia.
    pub fn benvenuto_lingua(&self, lingua: &str) {
        if self.core.borrow().settings().str("language") == lingua {
            return;
        }
        self.imposta("language", Value::String(lingua.to_owned()));
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Benvenuto>().set_errore(Default::default());
        }
    }

    /// "Sì, ripristina backup…": apre la scelta del file JSON.
    pub fn benvenuto_ripristina(&self) {
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Benvenuto>().set_errore(Default::default());
        }
        let lang = self.lang.get();
        self.scegli_backup_benvenuto(tr(lang, "backupRestore"));
    }

    /// Esito della lettura del file scelto dal benvenuto: al primo avvio non ci sono solve da
    /// perdere, quindi ripristina subito senza chiedere un'ulteriore conferma, poi passa al passo
    /// dell'account (se non già connesso).
    pub(super) fn benvenuto_file_backup(&self, esito: Result<String, String>) {
        let testo = match esito {
            Ok(t) => t,
            Err(e) => {
                if let Some(ui) = self.ui.upgrade() {
                    ui.global::<Benvenuto>().set_errore(e.into());
                }
                return;
            }
        };
        let esito = self.core.borrow_mut().restore_backup(&testo);
        match esito {
            Ok(r) => {
                // il backup ripristinato potrebbe avere `onboarding_done: false`
                let _ = self.core.borrow_mut().set_setting("onboarding_done", Value::Bool(true));
                self.ricarica();
                let lang = self.lang.get();
                let lasciate = if r.left_out.is_empty() { String::new() } else { format!(" · {}", trf(lang, "leftOut", &[&r.left_out.join(", ")])) };
                let msg = trf(lang, "backupRestored", &[&r.sessions.to_string(), &r.solves.to_string()]) + &lasciate;
                if let Some(ui) = self.ui.upgrade() {
                    if ui.global::<Account>().get_connesso() {
                        self.benvenuto_chiudi_interno();
                        ui.invoke_riprendi_tasti();
                        self.avviso(msg, None);
                        self.aggiornamenti_programma_popup(150);
                    } else {
                        let b = ui.global::<Benvenuto>();
                        b.set_errore(Default::default());
                        b.set_nota_ripristino(msg.into());
                        b.set_passo(1);
                    }
                }
            }
            Err(e) => {
                if let Some(ui) = self.ui.upgrade() {
                    ui.global::<Benvenuto>().set_errore(e.into());
                }
            }
        }
    }

    fn benvenuto_chiudi_interno(&self) {
        let mut st = self.benvenuto.borrow_mut();
        st.pendente = false;
        st.timer.stop();
        drop(st);
        if let Some(ui) = self.ui.upgrade() {
            let b = ui.global::<Benvenuto>();
            b.set_aperta(false);
            b.set_errore(Default::default());
            b.set_nota_ripristino(Default::default());
        }
    }
}
