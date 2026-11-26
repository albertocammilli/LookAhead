//! Controllo e installazione degli aggiornamenti da GitHub Releases per l'app nativa.
//!
//! Controlla al più una volta ogni 24 ore all'avvio (in background, mai durante una solve) e su
//! richiesta da Impostazioni → Aggiornamenti. Scarica `LookAhead-Setup.exe` in `%TEMP%`, ne
//! verifica lo SHA-256 quando disponibile e lo avvia chiudendo l'app per l'aggiornamento sul posto.

use la_core::model::Lang;
use la_sync::{APP_VERSION, UpdateCheck, UpdateInfo, check_github_update, download_and_verify_installer};
use slint::ComponentHandle;

use super::{App, sull_app};
use crate::{Aggiornamenti, sistema, testi};

/// Intervallo minimo tra due controlli automatici all'avvio (24 ore, in millisecondi).
const INTERVALLO_AUTO_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Default)]
pub(super) struct StatoAggiornamenti {
    controllando: bool,
    scaricando: bool,
    trovato: Option<UpdateInfo>,
    ultimo_controllo_ok: bool,
    errore: Option<String>,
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
                "Verifica automaticamente una volta al giorno se è disponibile una nuova versione su GitHub.",
                "Automatically checks once a day if a newer release is available on GitHub.",
            )
            .into(),
        );
        g.set_t_note_titolo(testi::t(lang, "Novità", "What's new").into());
        self.aggiornamenti_aggiorna_stato();
    }

    /// Parte dopo il primo disegno: legge la preferenza di controllo automatico e, se passate
    /// almeno 24 ore dall'ultimo controllo, verifica in background su GitHub.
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
        let now = chrono::Utc::now().timestamp_millis();
        let ultimo = self
            .core
            .borrow()
            .db()
            .meta("update_checked_at")
            .ok()
            .flatten()
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        if now.saturating_sub(ultimo) >= INTERVALLO_AUTO_MS {
            self.aggiornamenti_controlla(false);
        }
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

    fn aggiornamenti_controllo_finito(&self, res: Result<UpdateCheck, String>, manuale: bool) {
        let lang = self.lang.get();
        {
            let mut st = self.aggiornamenti.borrow_mut();
            st.controllando = false;
            match &res {
                Ok(UpdateCheck::UpToDate { .. }) => {
                    st.trovato = None;
                    st.ultimo_controllo_ok = true;
                    st.errore = None;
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
        if let Ok(UpdateCheck::Available(info)) = res {
            let avviso = if lang == Lang::It {
                format!("Aggiornamento disponibile: v{} (Impostazioni → Aggiornamenti)", info.version)
            } else {
                format!("Update available: v{} (Settings → Updates)", info.version)
            };
            self.avviso(avviso, None);
        } else if manuale && matches!(res, Ok(UpdateCheck::UpToDate { .. })) {
            self.avviso(testi::t(lang, "Look Ahead è già aggiornato.", "Look Ahead is up to date."), None);
        }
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
            (url, info.sha256, info.version)
        };
        if let Some(ui) = self.ui.upgrade() {
            let g = ui.global::<Aggiornamenti>();
            g.set_scaricando(true);
            g.set_errore("".into());
        }
        self.aggiornamenti_aggiorna_stato();

        let dest = std::env::temp_dir().join(format!("LookAhead-Setup-{version}.exe"));
        let _ = std::thread::Builder::new().name("updates-dl".into()).spawn(move || {
            let res = download_and_verify_installer(&url, sha.as_deref(), &dest);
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
                            if let Some(ui) = app.ui.upgrade() {
                                ui.global::<Aggiornamenti>().set_errore(msg.into());
                            }
                        }
                    }
                    Err(e) => {
                        app.aggiornamenti.borrow_mut().errore = Some(e.clone());
                        if let Some(ui) = app.ui.upgrade() {
                            ui.global::<Aggiornamenti>().set_errore(e.into());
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
        let (testo, livello) = if st.scaricando {
            (testi::t(lang, "Download dell'installer in corso…", "Downloading installer…"), 1)
        } else if st.controllando {
            (testi::t(lang, "Controllo su GitHub in corso…", "Checking GitHub…"), 1)
        } else if st.errore.is_some() {
            (testi::t(lang, "Controllo non riuscito", "Check failed"), 2)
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
        };
        let g = ui.global::<Aggiornamenti>();
        g.set_stato(testo.into());
        g.set_livello_stato(livello);
    }
}
