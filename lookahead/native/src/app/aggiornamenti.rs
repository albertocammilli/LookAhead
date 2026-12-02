//! Controllo e installazione degli aggiornamenti da GitHub Releases per l'app nativa.
//!
//! Controlla automaticamente a ogni avvio (in background, mai durante una solve) e su richiesta
//! da Impostazioni → Aggiornamenti. Quando il controllo all'avvio trova una versione più recente,
//! apre la finestra di aggiornamento (`FinestraAggiornamento`) appena l'interfaccia è libera.
//! Scarica `LookAhead-Setup.exe` in `%TEMP%`, ne verifica lo SHA-256 quando disponibile e lo
//! avvia chiudendo l'app per l'aggiornamento sul posto.

use std::time::Duration;

use la_core::model::Lang;
use la_sync::{APP_VERSION, UpdateCheck, UpdateInfo, check_github_update, download_and_verify_installer_lang};
use slint::{ComponentHandle, TimerMode};

use super::{App, sull_app};
use crate::{Aggiornamenti, Benvenuto, Dati, Gara, Imp, Obiettivi, Ripro, Trainer, sistema, testi};

#[derive(Default)]
pub(super) struct StatoAggiornamenti {
    controllando: bool,
    scaricando: bool,
    trovato: Option<UpdateInfo>,
    ultimo_controllo_ok: bool,
    errore: Option<String>,
    /// Vero quando un aggiornamento trovato attende di aprire il popup appena intro, benvenuto,
    /// solve e altre finestre sono liberi.
    popup_pendente: bool,
    popup_timer: slint::Timer,
}

impl App {
    /// Aggiorna tutti i testi localizzati del globale `Aggiornamenti`.
    pub fn aggiornamenti_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let g = ui.global::<Aggiornamenti>();
        g.set_versione(APP_VERSION.into());
        g.set_t_versione_attuale(testi::t(lang, "Versione installata", "Installed version").into());
        g.set_t_controlla(testi::t(lang, "Controlla ora", "Check now").into());
        g.set_t_controllando(testi::t(lang, "Controllo in corso…", "Checking…").into());
        g.set_t_installa(testi::t(lang, "Scarica e installa", "Download & install").into());
        g.set_t_scaricando(testi::t(lang, "Download in corso…", "Downloading…").into());
        g.set_t_apri_github(testi::t(lang, "Apri su GitHub", "Open on GitHub").into());
        g.set_t_auto_titolo(testi::t(lang, "Controlla gli aggiornamenti all'avvio", "Check for updates on startup").into());
        g.set_t_auto_aiuto(
            testi::t(
                lang,
                "Verifica automaticamente all'avvio se è disponibile una nuova versione su GitHub.",
                "Automatically checks on startup if a newer release is available on GitHub.",
            )
            .into(),
        );
        g.set_t_note_titolo(testi::t(lang, "Novità", "What's new").into());
        g.set_t_popup_titolo(testi::t(lang, "Aggiornamento disponibile", "Update available").into());
        g.set_t_popup_corpo(
            testi::t(
                lang,
                "È disponibile una nuova versione di Look Ahead. Puoi scaricarla e installarla subito.",
                "A new version of Look Ahead is available. You can download and install it right away.",
            )
            .into(),
        );
        g.set_t_piu_tardi(testi::t(lang, "Più tardi", "Later").into());
        g.set_t_chiudi(testi::t(lang, "Chiudi", "Close").into());
        self.aggiornamenti_aggiorna_stato();
    }

    /// Parte dopo il primo disegno: legge la preferenza di controllo automatico e, se attiva,
    /// verifica subito in background su GitHub.
    pub(super) fn aggiornamenti_avvia(&self) {
        let auto = self
            .core
            .borrow()
            .db()
            .meta("auto_check_updates")
            .ok()
            .flatten()
            .as_deref()
            != Some("0");
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Aggiornamenti>().set_auto_controllo(auto);
        }
        self.aggiornamenti_testi();

        if !auto || std::env::var_os("LOOKAHEAD_FOTO").is_some() {
            return;
        }
        self.aggiornamenti_controlla(false);
    }

    pub fn aggiornamenti_cambia_auto(&self, attivo: bool) {
        let _ = self
            .core
            .borrow()
            .db()
            .set_meta("auto_check_updates", if attivo { "1" } else { "0" });
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Aggiornamenti>().set_auto_controllo(attivo);
        }
    }

    pub fn aggiornamenti_controlla(&self, manuale: bool) {
        {
            let mut st = self.aggiornamenti.borrow_mut();
            if st.controllando || st.scaricando {
                return;
            }
            st.controllando = true;
            if manuale {
                st.errore = None;
            }
        }
        if let Some(ui) = self.ui.upgrade() {
            let g = ui.global::<Aggiornamenti>();
            g.set_controllando(true);
            if manuale {
                g.set_errore("".into());
            }
        }
        self.aggiornamenti_aggiorna_stato();

        let _ = std::thread::Builder::new().name("updates-check".into()).spawn(move || {
            let res = check_github_update(APP_VERSION);
            sull_app(move |app| app.aggiornamenti_controllo_finito(res, manuale));
        });
    }

    pub(super) fn aggiornamenti_controllo_finito(&self, res: Result<UpdateCheck, String>, manuale: bool) {
        let lang = self.lang.get();
        {
            let mut st = self.aggiornamenti.borrow_mut();
            st.controllando = false;
            match &res {
                Ok(UpdateCheck::UpToDate { .. }) => {
                    st.trovato = None;
                    st.ultimo_controllo_ok = true;
                    st.errore = None;
                    st.popup_pendente = false;
                }
                Ok(UpdateCheck::Available(info)) => {
                    st.trovato = Some(info.clone());
                    st.ultimo_controllo_ok = true;
                    st.errore = None;
                }
                Err(e) => {
                    if manuale {
                        st.errore = Some(if lang == Lang::It {
                            format!("Impossibile controllare gli aggiornamenti: {e}")
                        } else {
                            format!("Could not check for updates: {e}")
                        });
                    }
                }
            }
        }
        if res.is_ok() {
            let now = chrono::Utc::now().timestamp_millis();
            let _ = self.core.borrow().db().set_meta("update_checked_at", &now.to_string());
        }
        let imp_aperta = self.ui.upgrade().is_some_and(|ui| ui.global::<Imp>().get_aperta());
        if let Some(ui) = self.ui.upgrade() {
            let g = ui.global::<Aggiornamenti>();
            g.set_controllando(false);
            match &res {
                Ok(UpdateCheck::Available(info)) => {
                    g.set_disponibile(true);
                    g.set_nuova_versione(info.version.as_str().into());
                    g.set_note(info.notes.as_str().into());
                    g.set_con_installer(info.installer_url.is_some());
                    g.set_errore("".into());
                }
                Ok(UpdateCheck::UpToDate { .. }) => {
                    g.set_disponibile(false);
                    g.set_nuova_versione("".into());
                    g.set_note("".into());
                    g.set_con_installer(false);
                    g.set_errore("".into());
                }
                Err(_) => {
                    if let Some(err) = self.aggiornamenti.borrow().errore.clone() {
                        g.set_errore(err.into());
                    }
                }
            }
        }
        self.aggiornamenti_aggiorna_stato();
        if matches!(res, Ok(UpdateCheck::Available(_))) {
            // Controllo automatico all'avvio (o manuale se nel frattempo le Impostazioni sono state
            // chiuse): mostra il popup appena l'app è libera. Con le Impostazioni già aperte su
            // un controllo manuale l'utente vede subito la scheda con "Scarica e installa".
            if !manuale || !imp_aperta {
                self.aggiornamenti.borrow_mut().popup_pendente = true;
                self.aggiornamenti_apri_popup_se_libero();
            }
        } else if manuale && matches!(res, Ok(UpdateCheck::UpToDate { .. })) {
            self.avviso(testi::t(lang, "Look Ahead è già aggiornato.", "Look Ahead is up to date."), None);
        }
    }

    /// Programma un tentativo di apertura del popup dopo `ritardo_ms` (usato al termine di intro
    /// o benvenuto, così il popup non compare di colpo sul fotogramma di chiusura).
    pub(super) fn aggiornamenti_programma_popup(&self, ritardo_ms: u64) {
        let st = self.aggiornamenti.borrow();
        if !st.popup_pendente {
            return;
        }
        let me = self.me.clone();
        st.popup_timer.start(TimerMode::SingleShot, Duration::from_millis(ritardo_ms), move || {
            if let Some(app) = me.upgrade() {
                app.aggiornamenti_apri_popup_se_libero();
            }
        });
    }

    /// Apre la finestra popup dell'aggiornamento se ce n'è uno in attesa e l'interfaccia è libera
    /// (mai durante l'intro, il benvenuto, una solve, una gara o un'altra finestra aperta).
    pub(super) fn aggiornamenti_apri_popup_se_libero(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        {
            let st = self.aggiornamenti.borrow();
            if !st.popup_pendente || st.trovato.is_none() || st.scaricando {
                return;
            }
        }
        if self.intro_attiva()
            || self.benvenuto_in_attesa()
            || self.occupato()
            || self.gara_attiva()
            || ui.global::<Benvenuto>().get_aperta()
            || ui.global::<Dati>().get_domanda().aperta
            || ui.global::<Imp>().get_aperta()
            || ui.global::<Gara>().get_aperta()
            || ui.global::<Obiettivi>().get_aperta()
            || ui.global::<Ripro>().get_aperta()
            || ui.global::<Trainer>().get_aperta()
        {
            return;
        }
        {
            let mut st = self.aggiornamenti.borrow_mut();
            st.popup_pendente = false;
            st.popup_timer.stop();
        }
        self.aggiornamenti_testi();
        ui.global::<Aggiornamenti>().set_popup_aperta(true);
        ui.invoke_apri_aggiornamento();
    }

    /// Cancella l'apertura in attesa del popup (es. l'utente ha già aperto Impostazioni → Aggiornamenti).
    pub(super) fn aggiornamenti_annulla_popup_pendente(&self) {
        let mut st = self.aggiornamenti.borrow_mut();
        st.popup_pendente = false;
        st.popup_timer.stop();
    }

    /// Chiude la finestra popup dell'aggiornamento e riporta il fuoco al timer.
    pub fn aggiornamenti_chiudi_popup(&self) {
        {
            let mut st = self.aggiornamenti.borrow_mut();
            st.popup_pendente = false;
            st.popup_timer.stop();
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Aggiornamenti>().set_popup_aperta(false);
            ui.invoke_riprendi_tasti();
        }
    }

    /// Per le schermate senza finestra (`foto.rs`): popola un aggiornamento fittizio e apre il popup.
    /// `arg`: `""` = normale con note e installer; `"scarica"` = in download; `"errore"` = errore;
    /// `"senza-installer"` = solo link GitHub.
    pub fn aggiornamenti_foto_popup(&self, arg: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let note = if lang == Lang::It {
            "• Controllo automatico degli aggiornamenti all'avvio con finestra di installazione.\n• Migliorata la fluidità del grafico grande e la leggibilità dei pannelli.\n• Correzioni minori nella sincronizzazione dell'account."
        } else {
            "• Automatic update check on startup with one-click install popup.\n• Smoother large chart zoom and improved panel readability.\n• Minor account sync fixes."
        };
        let info = UpdateInfo {
            version: "0.2.0".to_owned(),
            notes: note.to_owned(),
            page_url: "https://github.com/albertocammilli/LookAhead/releases/tag/v0.2.0".to_owned(),
            installer_url: (arg != "senza-installer").then(|| "https://example.com/LookAhead-Setup.exe".to_owned()),
            sha256: None,
        };
        {
            let mut st = self.aggiornamenti.borrow_mut();
            st.trovato = Some(info.clone());
            st.ultimo_controllo_ok = true;
            st.controllando = false;
            st.scaricando = arg == "scarica";
            st.errore = (arg == "errore").then(|| {
                testi::t(
                    lang,
                    "Controllo integrità SHA-256 non riuscito: file non valido.",
                    "SHA-256 integrity check failed: invalid file.",
                )
            });
            st.popup_pendente = false;
        }
        self.aggiornamenti_testi();
        let g = ui.global::<Aggiornamenti>();
        g.set_disponibile(true);
        g.set_nuova_versione(info.version.as_str().into());
        g.set_note(info.notes.as_str().into());
        g.set_con_installer(info.installer_url.is_some());
        g.set_scaricando(arg == "scarica");
        g.set_errore(self.aggiornamenti.borrow().errore.clone().unwrap_or_default().into());
        self.aggiornamenti_aggiorna_stato();
        g.set_popup_aperta(true);
        ui.invoke_apri_aggiornamento();
    }

    pub fn aggiornamenti_apri_pagina(&self) {
        let url = self
            .aggiornamenti
            .borrow()
            .trovato
            .as_ref()
            .map(|i| i.page_url.clone())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| format!("https://github.com/{}/releases", la_sync::updates::update_repo()));
        let _ = std::thread::Builder::new().name("updates-link".into()).spawn(move || {
            sistema::apri_link(&url);
        });
    }

    pub fn aggiornamenti_installa(&self) {
        let (url, sha, version) = {
            let mut st = self.aggiornamenti.borrow_mut();
            if st.scaricando || st.controllando {
                return;
            }
            let Some(info) = st.trovato.clone() else { return };
            let Some(url) = info.installer_url else {
                drop(st);
                self.aggiornamenti_apri_pagina();
                return;
            };
            st.scaricando = true;
            st.errore = None;
            st.popup_pendente = false;
            st.popup_timer.stop();
            (url, info.sha256, info.version)
        };
        if let Some(ui) = self.ui.upgrade() {
            let g = ui.global::<Aggiornamenti>();
            g.set_scaricando(true);
            g.set_errore("".into());
        }
        self.aggiornamenti_aggiorna_stato();

        let lang = self.lang.get();
        let dest = std::env::temp_dir().join(format!("LookAhead-Setup-{version}.exe"));
        let _ = std::thread::Builder::new().name("updates-dl".into()).spawn(move || {
            let res = download_and_verify_installer_lang(&url, sha.as_deref(), &dest, lang);
            sull_app(move |app| {
                app.aggiornamenti.borrow_mut().scaricando = false;
                if let Some(ui) = app.ui.upgrade() {
                    ui.global::<Aggiornamenti>().set_scaricando(false);
                }
                match res {
                    Ok(path) => {
                        let percorso = path.to_string_lossy().into_owned();
                        if sistema::apri_link(&percorso) {
                            app.chiudi();
                            let _ = slint::quit_event_loop();
                        } else {
                            let msg = testi::t(
                                app.lang.get(),
                                "Download completato, ma impossibile avviare l'installer.",
                                "Download finished, but could not launch the installer.",
                            );
                            app.aggiornamenti.borrow_mut().errore = Some(msg.clone());
                            let visibile = app.ui.upgrade().is_some_and(|ui| {
                                ui.global::<Aggiornamenti>().set_errore(msg.as_str().into());
                                ui.global::<Aggiornamenti>().get_popup_aperta() || ui.global::<Imp>().get_aperta()
                            });
                            if !visibile {
                                app.avviso(msg, None);
                            }
                        }
                    }
                    Err(e) => {
                        app.aggiornamenti.borrow_mut().errore = Some(e.clone());
                        let visibile = app.ui.upgrade().is_some_and(|ui| {
                            ui.global::<Aggiornamenti>().set_errore(e.as_str().into());
                            ui.global::<Aggiornamenti>().get_popup_aperta() || ui.global::<Imp>().get_aperta()
                        });
                        if !visibile {
                            app.avviso(e, None);
                        }
                    }
                }
                app.aggiornamenti_aggiorna_stato();
            });
        });
    }

    fn aggiornamenti_aggiorna_stato(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let st = self.aggiornamenti.borrow();
        let (testo, livello) = stato_aggiornamenti(&st, lang);
        let g = ui.global::<Aggiornamenti>();
        g.set_stato(testo.into());
        g.set_livello_stato(livello);
    }
}

/// Calcola il testo e il livello di stato (0 = ok, 1 = in corso/avviso, 2 = errore) per la
/// sezione Aggiornamenti. Se un aggiornamento era già stato trovato e si verifica un errore
/// (es. download o verifica SHA-256), mostra "Aggiornamento non riuscito" invece di "Controllo non riuscito".
fn stato_aggiornamenti(st: &StatoAggiornamenti, lang: Lang) -> (String, i32) {
    if st.scaricando {
        (testi::t(lang, "Download dell'installer in corso…", "Downloading installer…"), 1)
    } else if st.controllando {
        (testi::t(lang, "Controllo su GitHub in corso…", "Checking GitHub…"), 1)
    } else if st.errore.is_some() {
        if st.trovato.is_some() {
            (testi::t(lang, "Aggiornamento non riuscito", "Update failed"), 2)
        } else {
            (testi::t(lang, "Controllo non riuscito", "Check failed"), 2)
        }
    } else if let Some(info) = &st.trovato {
        let s = if lang == Lang::It {
            format!("Nuova versione disponibile: v{}", info.version)
        } else {
            format!("New version available: v{}", info.version)
        };
        (s, 1)
    } else if st.ultimo_controllo_ok {
        (testi::t(lang, "Look Ahead è aggiornato", "Look Ahead is up to date"), 0)
    } else {
        (testi::t(lang, "Pronto al controllo", "Ready to check"), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info_finta() -> UpdateInfo {
        UpdateInfo {
            version: "0.2.0".to_owned(),
            notes: String::new(),
            page_url: String::new(),
            installer_url: Some("https://example.com/setup.exe".to_owned()),
            sha256: None,
        }
    }

    #[test]
    fn errore_distingue_controllo_e_aggiornamento_in_entrambe_le_lingue() {
        let solo_controllo = StatoAggiornamenti {
            errore: Some("timeout".into()),
            ..Default::default()
        };
        assert_eq!(stato_aggiornamenti(&solo_controllo, Lang::It), ("Controllo non riuscito".into(), 2));
        assert_eq!(stato_aggiornamenti(&solo_controllo, Lang::En), ("Check failed".into(), 2));

        let errore_download = StatoAggiornamenti {
            trovato: Some(info_finta()),
            errore: Some("SHA-256 mismatch".into()),
            ..Default::default()
        };
        assert_eq!(stato_aggiornamenti(&errore_download, Lang::It), ("Aggiornamento non riuscito".into(), 2));
        assert_eq!(stato_aggiornamenti(&errore_download, Lang::En), ("Update failed".into(), 2));
    }
}
