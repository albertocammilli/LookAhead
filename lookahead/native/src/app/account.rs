//! Account Supabase e sincronizzazione in background per l'interfaccia nativa.
//!
//! Tutte le chiamate di rete girano su un thread separato (mai sul thread dell'interfaccia né
//! durante una solve). Il database SQLite resta la fonte di verità: il thread di sync apre una
//! propria connessione WAL e, se arrivano modifiche dal cloud, chiede al thread dell'interfaccia
//! di ricaricare [`Core`] non appena il timer è fermo.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use la_core::model::Lang;
use la_store::db::Db;
use la_sync::{
    AccountAction, EsitoGoogle, OsKeyringStore, SessionTokens, SignUpOut, SupabaseClient, SupabaseConfig, SyncError, SyncReport,
    TokenStore, check_account_match, sync_once,
};
use slint::{ComponentHandle, TimerMode};

use super::{App, Attesa, sull_app};
use crate::{Account, Domanda, sistema, testi};

/// Stato locale dell'account e della sincronizzazione.
pub(super) struct StatoAccount {
    store: Arc<dyn TokenStore>,
    tokens: Option<SessionTokens>,
    /// Token appena ricevuti in attesa di conferma (unione dati offline o cambio account).
    in_attesa: Option<SessionTokens>,
    /// Email usata nel modulo OTP o recupero password.
    email_attesa: String,
    occupato: bool,
    sincronizzando: bool,
    /// Un pull ha modificato il DB mentre era in corso una solve o una gara: ricarica appena libero.
    ricarica_pendente: bool,
    ultimo_sync: Option<Instant>,
    ultimo_sync_ora: Option<i64>,
    offline: bool,
    errore_sync: Option<String>,
    /// Accesso con Google in attesa del browser: mettere a vero per annullarlo.
    google_annulla: Option<Arc<AtomicBool>>,
}

impl Default for StatoAccount {
    fn default() -> Self {
        StatoAccount {
            store: Arc::from(OsKeyringStore::auto()),
            tokens: None,
            in_attesa: None,
            email_attesa: String::new(),
            occupato: false,
            sincronizzando: false,
            ricarica_pendente: false,
            ultimo_sync: None,
            ultimo_sync_ora: None,
            offline: false,
            errore_sync: None,
            google_annulla: None,
        }
    }
}

impl App {
    /// Aggiorna tutti i testi localizzati del globale `Account`.
    pub fn account_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let a = ui.global::<Account>();
        a.set_t_accedi(testi::t(lang, "Accedi", "Sign in").into());
        a.set_t_registrati(testi::t(lang, "Crea account", "Create account").into());
        a.set_t_email("Email".into());
        a.set_t_email_esempio(testi::t(lang, "nome@esempio.com", "name@example.com").into());
        a.set_t_password("Password".into());
        a.set_t_password_conferma(testi::t(lang, "Conferma password", "Confirm password").into());
        a.set_t_nuova_password(testi::t(lang, "Nuova password", "New password").into());
        a.set_t_dimenticata(testi::t(lang, "Password dimenticata?", "Forgot password?").into());
        a.set_t_facoltativo(
            testi::t(
                lang,
                "L'account è facoltativo: i tuoi dati restano sempre salvati su questo dispositivo.",
                "An account is optional: your data always stays saved locally on this device.",
            )
            .into(),
        );
        a.set_t_codice_titolo(testi::t(lang, "Conferma la tua email", "Confirm your email").into());
        a.set_t_codice_aiuto(testi::t(lang, "Inserisci il codice a 6 cifre inviato a", "Enter the 6-digit code sent to").into());
        a.set_t_codice_label(testi::t(lang, "Codice a 6 cifre", "6-digit code").into());
        a.set_t_conferma(testi::t(lang, "Conferma", "Confirm").into());
        a.set_t_reinvia(testi::t(lang, "Invia di nuovo", "Resend code").into());
        a.set_t_indietro(testi::t(lang, "Indietro", "Back").into());
        a.set_t_recupera_titolo(testi::t(lang, "Recupera password", "Reset password").into());
        a.set_t_recupera_aiuto(
            testi::t(
                lang,
                "Ti invieremo un codice a 6 cifre per scegliere una nuova password.",
                "We'll send a 6-digit code so you can choose a new password.",
            )
            .into(),
        );
        a.set_t_invia_codice(testi::t(lang, "Invia codice", "Send code").into());
        a.set_t_imposta_password(testi::t(lang, "Imposta password", "Set new password").into());
        a.set_t_sincronizza(testi::t(lang, "Sincronizza ora", "Sync now").into());
        a.set_t_esci(testi::t(lang, "Esci", "Sign out").into());
        a.set_t_elimina_titolo(testi::t(lang, "Elimina account", "Delete account").into());
        a.set_t_elimina_aiuto(
            testi::t(
                lang,
                "Rimuove definitivamente l'account e tutti i dati dal cloud. I dati su questo dispositivo non vengono toccati.",
                "Permanently deletes your account and all cloud data. Local data on this device is kept untouched.",
            )
            .into(),
        );
        a.set_t_elimina(testi::t(lang, "Elimina account", "Delete account").into());
        a.set_t_attendi(testi::t(lang, "Attendere…", "Please wait…").into());
        a.set_t_google(testi::t(lang, "Continua con Google", "Continue with Google").into());
        a.set_t_oppure(testi::t(lang, "oppure", "or").into());
        a.set_t_google_titolo(testi::t(lang, "Continua nel browser", "Continue in your browser").into());
        a.set_t_google_aiuto(
            testi::t(
                lang,
                "Abbiamo aperto la pagina di Google nel browser. Scegli l'account e torna qui: l'accesso si completa da solo.",
                "We opened Google's page in your browser. Pick your account and come back here: sign-in completes on its own.",
            )
            .into(),
        );
        a.set_t_annulla(testi::t(lang, "Annulla", "Cancel").into());
        a.set_t_privacy(testi::t(lang, "Informativa sulla privacy", "Privacy Policy").into());
        a.set_t_termini(testi::t(lang, "Termini d'uso", "Terms of Use").into());
        a.set_t_consenso_1(testi::t(lang, "Ho almeno 14 anni e accetto i ", "I'm at least 14 and accept the ").into());
        a.set_t_consenso_2(testi::t(lang, "Ho letto l'", "I've read the ").into());
        self.account_aggiorna_stato();
    }

    /// Parte dopo il primo disegno: legge l'eventuale sessione dal portachiavi e avvia il
    /// controllo periodico di sincronizzazione (solo a timer fermo).
    pub(super) fn account_avvia(&self) {
        self.account_testi();
        let store = self.account.borrow().store.clone();
        let _ = std::thread::Builder::new().name("account-init".into()).spawn(move || {
            let loaded = store.load().ok().flatten();
            sull_app(move |app| {
                if let Some(tokens) = loaded {
                    let email = tokens.email.clone();
                    {
                        let mut acc = app.account.borrow_mut();
                        acc.tokens = Some(tokens);
                        acc.ultimo_sync_ora = app.core.borrow().db().meta("sync_last_at").ok().flatten().and_then(|s| s.parse().ok());
                    }
                    if let Some(ui) = app.ui.upgrade() {
                        let a = ui.global::<Account>();
                        a.set_email(email.into());
                        a.set_connesso(true);
                        a.set_schermata("connesso".into());
                    }
                    app.account_aggiorna_stato();
                    app.account_avvia_timer();
                    app.account_sincronizza_ora(false);
                }
            });
        });
    }

    fn account_avvia_timer(&self) {
        let me = self.me.clone();
        self.sync_timer.start(TimerMode::Repeated, Duration::from_secs(5), move || {
            if let Some(app) = me.upgrade() {
                app.account_tick();
            }
        });
    }

    /// Ogni 5 secondi, se l'utente è connesso e il timer è fermo:
    /// - applica un eventuale reload rimandato durante una solve;
    /// - invia subito se ci sono modifiche locali (coalescendo solve + penalità/annulla);
    /// - riceve dal cloud ogni 60 secondi.
    fn account_tick(&self) {
        if self.occupato() || self.gara_attiva() {
            return;
        }
        if self.account.borrow().ricarica_pendente {
            self.account.borrow_mut().ricarica_pendente = false;
            self.account_ricarica_core();
        }
        let (connesso, occupato, sincronizzando, dovuto_pull) = {
            let acc = self.account.borrow();
            let dovuto_pull = acc.ultimo_sync.is_none_or(|t| t.elapsed() >= Duration::from_secs(60));
            (acc.tokens.is_some(), acc.occupato, acc.sincronizzando, dovuto_pull)
        };
        if !connesso || occupato || sincronizzando {
            return;
        }
        let dirty = {
            let core = self.core.borrow();
            let db = core.db();
            db.dirty_count().unwrap_or(0) > 0 || db.meta("avatar_dirty").ok().flatten().as_deref() == Some("1")
        };
        if dirty || dovuto_pull {
            self.account_sincronizza_ora(false);
        }
    }

    // -- azioni dell'interfaccia -----------------------------------------------------------------

    pub fn account_vai(&self, schermata: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let a = ui.global::<Account>();
        a.set_errore("".into());
        a.set_nota("".into());
        a.set_recupero_inviato(false);
        a.set_accettato_termini(false);
        a.set_schermata(schermata.into());
    }

    pub fn account_accedi(&self, email: &str, password: &str) {
        let email = email.trim().to_owned();
        let password = password.to_owned();
        if email.is_empty() || password.is_empty() {
            self.account_errore(testi::t(self.lang.get(), "Inserisci email e password.", "Enter your email and password."));
            return;
        }
        self.account_set_occupato(true);
        let email_for_err = email.clone();
        let _ = std::thread::Builder::new().name("auth-signin".into()).spawn(move || {
            let client = SupabaseClient::new(SupabaseConfig::default());
            let res = client.sign_in(&email, &password);
            sull_app(move |app| {
                app.account_set_occupato(false);
                match res {
                    Ok(tokens) => app.account_dopo_accesso(tokens),
                    Err(SyncError::EmailNotConfirmed) => {
                        app.account.borrow_mut().email_attesa = email_for_err.clone();
                        if let Some(ui) = app.ui.upgrade() {
                            let a = ui.global::<Account>();
                            a.set_email(email_for_err.into());
                            a.set_schermata("codice".into());
                        }
                        app.account_errore(SyncError::EmailNotConfirmed.message(app.lang.get()));
                    }
                    Err(e) => app.account_errore(e.message(app.lang.get())),
                }
            });
        });
    }

    pub fn account_registrati(&self, email: &str, password: &str, conferma: &str) {
        let lang = self.lang.get();
        let accettato = self.ui.upgrade().is_some_and(|ui| ui.global::<Account>().get_accettato_termini());
        if !accettato {
            self.account_errore(testi::t(
                lang,
                "Conferma di avere almeno 14 anni e accetta i Termini d'uso.",
                "Confirm you are at least 14 and accept the Terms of Use.",
            ));
            return;
        }
        let email = email.trim().to_owned();
        let password = password.to_owned();
        if email.is_empty() {
            self.account_errore(testi::t(lang, "Inserisci il tuo indirizzo email.", "Enter your email address."));
            return;
        }
        if password.len() < 6 {
            self.account_errore(SyncError::WeakPassword.message(lang));
            return;
        }
        if password != conferma {
            self.account_errore(testi::t(lang, "Le due password non coincidono.", "Passwords do not match."));
            return;
        }
        self.account_set_occupato(true);
        let _ = std::thread::Builder::new().name("auth-signup".into()).spawn(move || {
            let client = SupabaseClient::new(SupabaseConfig::default());
            let res = client.sign_up(&email, &password);
            sull_app(move |app| {
                app.account_set_occupato(false);
                match res {
                    Ok(SignUpOut::SignedIn(tokens)) => app.account_dopo_accesso(tokens),
                    Ok(SignUpOut::NeedsConfirmation { email }) => {
                        app.account.borrow_mut().email_attesa = email.clone();
                        if let Some(ui) = app.ui.upgrade() {
                            let a = ui.global::<Account>();
                            a.set_email(email.into());
                            a.set_schermata("codice".into());
                            a.set_errore("".into());
                            a.set_nota(
                                testi::t(
                                    app.lang.get(),
                                    "Codice inviato! Controlla la tua email (anche lo spam).",
                                    "Code sent! Check your email (and spam folder).",
                                )
                                .into(),
                            );
                        }
                    }
                    Err(e) => app.account_errore(e.message(app.lang.get())),
                }
            });
        });
    }

    pub fn account_verifica_codice(&self, codice: &str) {
        let email = self.account.borrow().email_attesa.clone();
        let codice = codice.trim().to_owned();
        if email.is_empty() {
            self.account_vai("accedi");
            return;
        }
        self.account_set_occupato(true);
        let _ = std::thread::Builder::new().name("auth-verify".into()).spawn(move || {
            let client = SupabaseClient::new(SupabaseConfig::default());
            let res = client.verify_signup_otp(&email, &codice);
            sull_app(move |app| {
                app.account_set_occupato(false);
                match res {
                    Ok(tokens) => app.account_dopo_accesso(tokens),
                    Err(e) => app.account_errore(e.message(app.lang.get())),
                }
            });
        });
    }

    pub fn account_reinvia_codice(&self) {
        let email = self.account.borrow().email_attesa.clone();
        if email.is_empty() {
            return;
        }
        self.account_set_occupato(true);
        let _ = std::thread::Builder::new().name("auth-resend".into()).spawn(move || {
            let client = SupabaseClient::new(SupabaseConfig::default());
            let res = client.resend_signup_otp(&email);
            sull_app(move |app| {
                app.account_set_occupato(false);
                match res {
                    Ok(()) => {
                        if let Some(ui) = app.ui.upgrade() {
                            let a = ui.global::<Account>();
                            a.set_errore("".into());
                            a.set_nota(testi::t(app.lang.get(), "Nuovo codice inviato.", "New code sent.").into());
                        }
                    }
                    Err(e) => app.account_errore(e.message(app.lang.get())),
                }
            });
        });
    }

    pub fn account_invia_recupero(&self, email: &str) {
        let email = email.trim().to_owned();
        if email.is_empty() {
            self.account_errore(testi::t(self.lang.get(), "Inserisci il tuo indirizzo email.", "Enter your email address."));
            return;
        }
        self.account_set_occupato(true);
        let email_saved = email.clone();
        let _ = std::thread::Builder::new().name("auth-recover".into()).spawn(move || {
            let client = SupabaseClient::new(SupabaseConfig::default());
            let res = client.send_recovery_otp(&email);
            sull_app(move |app| {
                app.account_set_occupato(false);
                match res {
                    Ok(()) => {
                        app.account.borrow_mut().email_attesa = email_saved.clone();
                        if let Some(ui) = app.ui.upgrade() {
                            let a = ui.global::<Account>();
                            a.set_email(email_saved.into());
                            a.set_recupero_inviato(true);
                            a.set_errore("".into());
                            a.set_nota(testi::t(app.lang.get(), "Codice inviato! Controlla la tua email.", "Code sent! Check your email.").into());
                        }
                    }
                    Err(e) => app.account_errore(e.message(app.lang.get())),
                }
            });
        });
    }

    pub fn account_conferma_recupero(&self, codice: &str, nuova_password: &str) {
        let lang = self.lang.get();
        let email = self.account.borrow().email_attesa.clone();
        let codice = codice.trim().to_owned();
        let nuova_password = nuova_password.to_owned();
        if nuova_password.len() < 6 {
            self.account_errore(SyncError::WeakPassword.message(lang));
            return;
        }
        self.account_set_occupato(true);
        let _ = std::thread::Builder::new().name("auth-reset".into()).spawn(move || {
            let client = SupabaseClient::new(SupabaseConfig::default());
            let res = client
                .verify_recovery_otp(&email, &codice)
                .and_then(|tokens| client.update_password(&tokens.access_token, &nuova_password).map(|()| tokens));
            sull_app(move |app| {
                app.account_set_occupato(false);
                match res {
                    Ok(tokens) => {
                        app.avviso(testi::t(app.lang.get(), "Password aggiornata.", "Password updated."), None);
                        app.account_dopo_accesso(tokens);
                    }
                    Err(e) => app.account_errore(e.message(app.lang.get())),
                }
            });
        });
    }

    /// Accesso (o registrazione) con Google: apre il browser e aspetta il ritorno su un thread.
    pub fn account_google(&self) {
        if self.account.borrow().occupato {
            return;
        }
        let lang = self.lang.get();
        let consenso_mancante = self.ui.upgrade().is_some_and(|ui| {
            let a = ui.global::<Account>();
            a.get_schermata() == "registrati" && !a.get_accettato_termini()
        });
        if consenso_mancante {
            self.account_errore(testi::t(
                lang,
                "Conferma di avere almeno 14 anni e accetta i Termini d'uso per continuare.",
                "Confirm you are at least 14 and accept the Terms of Use to continue.",
            ));
            return;
        }
        let annulla = Arc::new(AtomicBool::new(false));
        self.account.borrow_mut().google_annulla = Some(annulla.clone());
        self.account_set_occupato(true);
        self.account_vai("google");
        let _ = std::thread::Builder::new().name("auth-google".into()).spawn(move || {
            let client = SupabaseClient::new(SupabaseConfig::default());
            let res = (|| {
                if !client.google_enabled()? {
                    return Err(SyncError::OAuthProviderDisabled);
                }
                let login = client.google_start()?;
                if !sistema::apri_link(&login.url) {
                    return Err(SyncError::Server(testi::t(lang, "impossibile aprire il browser", "could not open the browser")));
                }
                match login.attendi(&annulla, Duration::from_secs(10 * 60), lang)? {
                    EsitoGoogle::Annullato => Ok(None),
                    EsitoGoogle::Codice(codice) => client.exchange_pkce(&login, &codice).map(Some),
                }
            })();
            sull_app(move |app| {
                app.account.borrow_mut().google_annulla = None;
                app.account_set_occupato(false);
                app.account_vai("accedi");
                match res {
                    Ok(Some(tokens)) => app.account_dopo_accesso(tokens),
                    Ok(None) => {}
                    Err(e) => app.account_errore(e.message(app.lang.get())),
                }
            });
        });
    }

    /// Smette di aspettare il ritorno dal browser.
    pub fn account_google_annulla(&self) {
        if let Some(annulla) = self.account.borrow().google_annulla.as_ref() {
            annulla.store(true, Ordering::Relaxed);
        }
    }

    /// Gestisce il collegamento sicuro tra i token appena ottenuti e il database locale.
    fn account_dopo_accesso(&self, tokens: SessionTokens) {
        let action = match check_account_match(self.core.borrow().db(), tokens.user_id) {
            Ok(a) => a,
            Err(e) => {
                self.account_errore(e.message(self.lang.get()));
                return;
            }
        };
        let lang = self.lang.get();
        match action {
            AccountAction::FreshInstall => {
                let db = self.core.borrow();
                let _ = db.db().delete_meta("sync_cursor");
                let _ = db.db().delete_meta("sync_last_at");
                drop(db);
                self.account_completa_accesso(tokens, false);
            }
            AccountAction::SameAccount => {
                self.account_completa_accesso(tokens, false);
            }
            AccountAction::NeedsMerge { solves, sessions } => {
                self.account.borrow_mut().in_attesa = Some(tokens);
                self.chiudi_impostazioni();
                self.chiedi(
                    Domanda {
                        titolo: testi::t(lang, "Dati locali su questo dispositivo", "Local data on this device").into(),
                        testo: if lang == Lang::It {
                            format!(
                                "Su questo dispositivo ci sono {solves} solve in {sessions} sessioni. Vuoi unirle a questo account o caricare solo i dati già salvati nell'account? In entrambi i casi verrà salvata una copia di sicurezza locale."
                            )
                        } else {
                            format!(
                                "This device has {solves} solves across {sessions} sessions. Merge them into this account, or load only what's already saved in the account? A local safety copy will be saved either way."
                            )
                        }
                        .into(),
                        secondaria: testi::t(lang, "Solo dati account", "Account data only").into(),
                        conferma: testi::t(lang, "Unisci e sincronizza", "Merge & sync").into(),
                        ..Default::default()
                    },
                    Attesa::AccountAccesso,
                );
            }
            AccountAction::DifferentAccount { solves, sessions, .. } => {
                self.account.borrow_mut().in_attesa = Some(tokens);
                self.chiudi_impostazioni();
                self.chiedi(
                    Domanda {
                        titolo: testi::t(lang, "Account diverso su questo dispositivo", "Different account on this device").into(),
                        testo: if lang == Lang::It {
                            format!(
                                "Questo dispositivo era collegato a un altro account ({solves} solve in {sessions} sessioni). Vuoi unire questi dati al nuovo account o caricare solo i dati del nuovo account? In entrambi i casi verrà salvata una copia di sicurezza locale."
                            )
                        } else {
                            format!(
                                "This device was linked to another account ({solves} solves across {sessions} sessions). Merge this local data into the new account, or load only the new account's data? A local safety copy will be saved either way."
                            )
                        }
                        .into(),
                        secondaria: testi::t(lang, "Solo dati account", "Account data only").into(),
                        conferma: testi::t(lang, "Unisci e sincronizza", "Merge & sync").into(),
                        ..Default::default()
                    },
                    Attesa::AccountAccesso,
                );
            }
        }
    }

    pub(super) fn account_annulla_attesa(&self) {
        self.account.borrow_mut().in_attesa = None;
    }

    pub(super) fn account_unisci_ok(&self) {
        let Some(tokens) = self.account.borrow_mut().in_attesa.take() else { return };
        // Copia di sicurezza locale prima dell'unione, ripristinabile all'uscita o eliminazione
        if let Err(e) = self.core.borrow().save_pre_login_backup() {
            self.errore(e);
            return;
        }
        {
            let core = self.core.borrow();
            let db = core.db();
            // Azzera il cursore così anche passando da un altro account arrivano tutti i dati del nuovo
            let _ = db.delete_meta("sync_cursor");
            let _ = db.delete_meta("sync_last_at");
            let _ = db.mark_all_dirty();
            // Se esiste già un avatar locale, segnalo da inviare conservando la sua data reale
            let _ = la_sync::mark_local_avatar_for_merge(db, &self.dati);
        }
        self.account_completa_accesso(tokens, true);
    }

    pub(super) fn account_solo_account_ok(&self) {
        let Some(tokens) = self.account.borrow_mut().in_attesa.take() else { return };
        // Copia di sicurezza locale prima di caricare solo i dati dell'account
        if let Err(e) = self.core.borrow().save_pre_login_backup() {
            self.errore(e);
            return;
        }
        if let Err(e) = self.core.borrow_mut().clear_account_data() {
            self.errore(e);
            return;
        }
        self.ricarica();
        self.account_completa_accesso(tokens, true);
    }

    fn account_completa_accesso(&self, tokens: SessionTokens, notifica: bool) {
        let store = self.account.borrow().store.clone();
        if let Err(e) = store.save(&tokens) {
            self.account_errore(e.message(self.lang.get()));
            return;
        }
        let email = tokens.email.clone();
        let _ = self.core.borrow().db().set_meta("sync_user_id", &tokens.user_id.to_string());
        {
            let mut acc = self.account.borrow_mut();
            acc.tokens = Some(tokens);
            acc.offline = false;
            acc.errore_sync = None;
        }
        if let Some(ui) = self.ui.upgrade() {
            let a = ui.global::<Account>();
            a.set_email(email.into());
            a.set_connesso(true);
            a.set_errore("".into());
            a.set_nota("".into());
            a.set_schermata("connesso".into());
        }
        self.account_aggiorna_stato();
        self.account_avvia_timer();
        self.account_sincronizza_ora(notifica);
    }

    pub fn account_sincronizza_ora(&self, manuale: bool) {
        let (tokens, store) = {
            let mut acc = self.account.borrow_mut();
            if acc.sincronizzando {
                return;
            }
            let Some(t) = acc.tokens.clone() else { return };
            acc.sincronizzando = true;
            (t, acc.store.clone())
        };
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Account>().set_sincronizzando(true);
            if manuale {
                ui.global::<Account>().set_errore("".into());
            }
        }
        self.account_aggiorna_stato();

        let db_path = self.dati.join("lookahead.db");
        let data_dir = self.dati.clone();
        let _ = std::thread::Builder::new().name("sync".into()).spawn(move || {
            let mut tokens = tokens;
            let orig_refresh = tokens.refresh_token.clone();
            let client = SupabaseClient::new(SupabaseConfig::default());
            let res: Result<(SyncReport, SessionTokens), SyncError> = Db::open(&db_path)
                .map_err(SyncError::from)
                .and_then(|db| sync_once(&client, &db, Some(&data_dir), &mut tokens).map(|r| (r, tokens.clone())));
            if let Ok((_, ref updated)) = res {
                if updated.refresh_token != orig_refresh {
                    let _ = store.save(updated);
                }
            }
            sull_app(move |app| app.account_sync_finito(res, manuale));
        });
    }

    fn account_sync_finito(&self, res: Result<(SyncReport, SessionTokens), SyncError>, manuale: bool) {
        {
            let mut acc = self.account.borrow_mut();
            acc.sincronizzando = false;
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Account>().set_sincronizzando(false);
        }
        let lang = self.lang.get();
        match res {
            Ok((report, tokens)) => {
                {
                    let mut acc = self.account.borrow_mut();
                    acc.tokens = Some(tokens);
                    acc.ultimo_sync = Some(Instant::now());
                    acc.ultimo_sync_ora = Some(chrono::Utc::now().timestamp_millis());
                    acc.offline = false;
                    acc.errore_sync = None;
                }
                if report.reload_needed {
                    if self.occupato() || self.gara_attiva() {
                        self.account.borrow_mut().ricarica_pendente = true;
                    } else {
                        self.account_ricarica_core();
                    }
                }
                if manuale {
                    self.avviso(testi::t(lang, "Sincronizzazione completata.", "Sync complete."), None);
                }
            }
            Err(e) => {
                let msg = e.message(lang);
                {
                    let mut acc = self.account.borrow_mut();
                    acc.ultimo_sync = Some(Instant::now());
                    acc.offline = e.is_offline();
                    acc.errore_sync = Some(msg.clone());
                }
                if matches!(e, SyncError::Unauthorized | SyncError::AccountDeleted) {
                    self.sync_timer.stop();
                    let _ = self.account.borrow().store.clear();
                    {
                        let mut acc = self.account.borrow_mut();
                        acc.tokens = None;
                        acc.ultimo_sync_ora = None;
                        acc.errore_sync = None;
                    }
                    if matches!(e, SyncError::AccountDeleted) {
                        let db = self.core.borrow();
                        let _ = db.db().delete_meta("sync_user_id");
                        let _ = db.db().delete_meta("sync_cursor");
                        let _ = db.db().delete_meta("sync_last_at");
                    }
                    if let Some(ui) = self.ui.upgrade() {
                        let a = ui.global::<Account>();
                        a.set_connesso(false);
                        a.set_email("".into());
                        a.set_schermata("accedi".into());
                        a.set_errore(msg.clone().into());
                    }
                } else if manuale {
                    self.account_errore(msg);
                }
            }
        }
        self.account_aggiorna_stato();
    }

    fn account_ricarica_core(&self) {
        if self.core.borrow_mut().reload_from_db().is_ok() {
            self.ricarica();
        }
    }

    pub fn account_esci(&self) {
        let lang = self.lang.get();
        let ha_copia = self.core.borrow().has_pre_login_backup();
        self.chiudi_impostazioni();
        let domanda = if ha_copia {
            Domanda {
                titolo: testi::t(lang, "Uscire dall'account?", "Sign out?").into(),
                testo: testi::t(
                    lang,
                    "Puoi tenere i dati di adesso su questo dispositivo oppure ripristinare la copia salvata prima dell'accesso.",
                    "You can keep your current data on this device or restore the local copy saved before signing in.",
                )
                .into(),
                secondaria: testi::t(lang, "Ripristina pre-accesso", "Restore pre-login").into(),
                conferma: testi::t(lang, "Esci", "Sign out").into(),
                ..Default::default()
            }
        } else {
            Domanda {
                titolo: testi::t(lang, "Uscire dall'account?", "Sign out?").into(),
                testo: testi::t(
                    lang,
                    "I tuoi tempi e le tue impostazioni restano salvati su questo dispositivo. Potrai accedere di nuovo quando vuoi.",
                    "Your solves and settings stay saved locally on this device. You can sign back in anytime.",
                )
                .into(),
                conferma: testi::t(lang, "Esci", "Sign out").into(),
                ..Default::default()
            }
        };
        self.chiedi(domanda, Attesa::AccountEsci);
    }

    pub(super) fn account_esci_ok(&self, ripristina_pre_accesso: bool) {
        let (tokens, store) = {
            let mut acc = self.account.borrow_mut();
            acc.errore_sync = None;
            acc.ultimo_sync_ora = None;
            acc.offline = false;
            (acc.tokens.take(), acc.store.clone())
        };
        self.sync_timer.stop();
        let _ = store.clear();
        if let Some(t) = tokens.filter(|t| !t.access_token.is_empty()) {
            let _ = std::thread::Builder::new().name("auth-signout".into()).spawn(move || {
                let client = SupabaseClient::new(SupabaseConfig::default());
                let _ = client.sign_out(&t.access_token);
            });
        }
        if let Some(ui) = self.ui.upgrade() {
            let a = ui.global::<Account>();
            a.set_connesso(false);
            a.set_email("".into());
            a.set_errore("".into());
            a.set_nota("".into());
            a.set_schermata("accedi".into());
        }
        if ripristina_pre_accesso {
            if let Err(e) = self.core.borrow_mut().restore_pre_login_backup() {
                self.errore(e);
                return;
            }
            self.ricarica();
            self.avviso(
                testi::t(
                    self.lang.get(),
                    "Disconnesso e dati pre-accesso ripristinati.",
                    "Signed out and restored pre-login data.",
                ),
                None,
            );
        } else {
            self.core.borrow().clear_pre_login_backup_link();
            self.avviso(testi::t(self.lang.get(), "Disconnesso dall'account.", "Signed out."), None);
        }
    }

    pub fn account_elimina(&self) {
        let lang = self.lang.get();
        let ha_copia = self.core.borrow().has_pre_login_backup();
        self.chiudi_impostazioni();
        let domanda = if ha_copia {
            Domanda {
                titolo: testi::t(lang, "Eliminare definitivamente l'account?", "Permanently delete account?").into(),
                testo: testi::t(
                    lang,
                    "Verranno rimossi l'account e tutti i dati salvati sul cloud. Questa azione non si può annullare. Su questo dispositivo puoi tenere i dati di adesso oppure ripristinare la copia salvata prima dell'accesso.",
                    "Your account and all cloud data will be permanently deleted. This cannot be undone. On this device, you can keep your current data or restore the copy saved before signing in.",
                )
                .into(),
                secondaria: testi::t(lang, "Elimina e ripristina", "Delete & restore").into(),
                conferma: testi::t(lang, "Elimina account", "Delete account").into(),
                pericolo: true,
                ..Default::default()
            }
        } else {
            Domanda {
                titolo: testi::t(lang, "Eliminare definitivamente l'account?", "Permanently delete account?").into(),
                testo: testi::t(
                    lang,
                    "Verranno rimossi l'account e tutti i dati salvati sul cloud. Questa azione non si può annullare. I dati su questo dispositivo restano intatti.",
                    "Your account and all cloud data will be permanently deleted. This cannot be undone. Local data on this device will not be removed.",
                )
                .into(),
                conferma: testi::t(lang, "Elimina account", "Delete account").into(),
                pericolo: true,
                ..Default::default()
            }
        };
        self.chiedi(domanda, Attesa::AccountElimina);
    }

    pub(super) fn account_elimina_ok(&self, ripristina_pre_accesso: bool) {
        let Some(tokens) = self.account.borrow().tokens.clone() else { return };
        let store = self.account.borrow().store.clone();
        self.account_set_occupato(true);
        let _ = std::thread::Builder::new().name("auth-delete".into()).spawn(move || {
            let client = SupabaseClient::new(SupabaseConfig::default());
            let mut tokens = tokens;
            let res = la_sync::ensure_fresh_tokens(&client, &mut tokens)
                .and_then(|_| client.delete_account(&tokens.access_token));
            if res.is_ok() {
                let _ = store.clear();
            }
            sull_app(move |app| {
                app.account_set_occupato(false);
                match res {
                    Ok(()) => {
                        app.sync_timer.stop();
                        {
                            let mut acc = app.account.borrow_mut();
                            acc.tokens = None;
                            acc.ultimo_sync_ora = None;
                            acc.errore_sync = None;
                            acc.offline = false;
                        }
                        if let Some(ui) = app.ui.upgrade() {
                            let a = ui.global::<Account>();
                            a.set_connesso(false);
                            a.set_email("".into());
                            a.set_errore("".into());
                            a.set_nota("".into());
                            a.set_schermata("accedi".into());
                        }
                        if ripristina_pre_accesso {
                            if let Err(e) = app.core.borrow_mut().restore_pre_login_backup() {
                                app.errore(e);
                                return;
                            }
                            app.ricarica();
                            app.avviso(
                                testi::t(
                                    app.lang.get(),
                                    "Account eliminato e dati pre-accesso ripristinati.",
                                    "Account deleted and pre-login data restored.",
                                ),
                                None,
                            );
                        } else {
                            {
                                let core = app.core.borrow();
                                let _ = core.db().delete_meta("sync_user_id");
                                let _ = core.db().delete_meta("sync_cursor");
                                let _ = core.db().delete_meta("sync_last_at");
                                core.clear_pre_login_backup_link();
                            }
                            app.avviso(testi::t(app.lang.get(), "Account eliminato.", "Account deleted."), None);
                        }
                    }
                    Err(e) => app.errore(e.message(app.lang.get())),
                }
            });
        });
    }

    // -- stato dell'interfaccia ------------------------------------------------------------------

    fn account_set_occupato(&self, si: bool) {
        self.account.borrow_mut().occupato = si;
        if let Some(ui) = self.ui.upgrade() {
            let a = ui.global::<Account>();
            a.set_occupato(si);
            if si {
                a.set_errore("".into());
            }
        }
    }

    fn account_errore(&self, msg: String) {
        if let Some(ui) = self.ui.upgrade() {
            let a = ui.global::<Account>();
            a.set_nota("".into());
            a.set_errore(msg.into());
        }
    }

    fn account_aggiorna_stato(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let acc = self.account.borrow();
        let (testo, livello) = if acc.sincronizzando {
            (testi::t(lang, "Sincronizzazione in corso…", "Syncing…"), 1)
        } else if acc.offline {
            (testi::t(lang, "Offline · in attesa di connessione", "Offline · waiting for connection"), 1)
        } else if let Some(err) = &acc.errore_sync {
            (err.clone(), 2)
        } else if let Some(ms) = acc.ultimo_sync_ora {
            let ora = chrono::DateTime::from_timestamp_millis(ms)
                .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
                .unwrap_or_default();
            let s = if lang == Lang::It { format!("Sincronizzato · {ora}") } else { format!("Synced · {ora}") };
            (s, 0)
        } else {
            (testi::t(lang, "Connesso", "Connected"), 0)
        };
        let a = ui.global::<Account>();
        a.set_stato(testo.into());
        a.set_livello_stato(livello);
    }

    /// Solo per le schermate senza finestra (`foto.rs`): imposta la schermata Account da guardare.
    pub fn foto_account(&self, schermata: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let a = ui.global::<Account>();
        a.set_errore("".into());
        a.set_nota("".into());
        a.set_recupero_inviato(false);
        match schermata {
            "connesso" => {
                a.set_email("marco.rossi@esempio.it".into());
                a.set_connesso(true);
                a.set_stato(testi::t(self.lang.get(), "Sincronizzato · 18:42", "Synced · 18:42").into());
                a.set_livello_stato(0);
                a.set_schermata("connesso".into());
            }
            "codice" => {
                a.set_email("marco.rossi@esempio.it".into());
                a.set_nota(testi::t(self.lang.get(), "Codice inviato! Controlla la tua email.", "Code sent! Check your email.").into());
                a.set_schermata("codice".into());
            }
            "recupera2" => {
                a.set_email("marco.rossi@esempio.it".into());
                a.set_recupero_inviato(true);
                a.set_schermata("recupera".into());
            }
            "domanda-cambia" => {
                let lang = self.lang.get();
                self.chiedi(
                    Domanda {
                        titolo: testi::t(lang, "Account diverso su questo dispositivo", "Different account on this device").into(),
                        testo: testi::t(
                            lang,
                            "Questo dispositivo era collegato a un altro account (124 solve in 3 sessioni). Vuoi unire questi dati al nuovo account o caricare solo i dati del nuovo account? In entrambi i casi verrà salvata una copia di sicurezza locale.",
                            "This device was linked to another account (124 solves across 3 sessions). Merge this local data into the new account, or load only the new account's data? A local safety copy will be saved either way.",
                        )
                        .into(),
                        secondaria: testi::t(lang, "Solo dati account", "Account data only").into(),
                        conferma: testi::t(lang, "Unisci e sincronizza", "Merge & sync").into(),
                        ..Default::default()
                    },
                    Attesa::AccountAccesso,
                );
            }
            "domanda-esci" => {
                let lang = self.lang.get();
                self.chiedi(
                    Domanda {
                        titolo: testi::t(lang, "Uscire dall'account?", "Sign out?").into(),
                        testo: testi::t(
                            lang,
                            "Puoi tenere i dati di adesso su questo dispositivo oppure ripristinare la copia salvata prima dell'accesso.",
                            "You can keep your current data on this device or restore the local copy saved before signing in.",
                        )
                        .into(),
                        secondaria: testi::t(lang, "Ripristina pre-accesso", "Restore pre-login").into(),
                        conferma: testi::t(lang, "Esci", "Sign out").into(),
                        ..Default::default()
                    },
                    Attesa::AccountEsci,
                );
            }
            "domanda-elimina" => {
                let lang = self.lang.get();
                self.chiedi(
                    Domanda {
                        titolo: testi::t(lang, "Eliminare definitivamente l'account?", "Permanently delete account?").into(),
                        testo: testi::t(
                            lang,
                            "Verranno rimossi l'account e tutti i dati salvati sul cloud. Questa azione non si può annullare. Su questo dispositivo puoi tenere i dati di adesso oppure ripristinare la copia salvata prima dell'accesso.",
                            "Your account and all cloud data will be permanently deleted. This cannot be undone. On this device, you can keep your current data or restore the copy saved before signing in.",
                        )
                        .into(),
                        secondaria: testi::t(lang, "Elimina e ripristina", "Delete & restore").into(),
                        conferma: testi::t(lang, "Elimina account", "Delete account").into(),
                        pericolo: true,
                        ..Default::default()
                    },
                    Attesa::AccountElimina,
                );
            }
            other => {
                a.set_connesso(false);
                a.set_schermata(other.into());
            }
        }
    }
}
