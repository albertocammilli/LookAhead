//! Conservazione sicura dei token nel portachiavi del sistema (Windows Credential Manager).
//!
//! Nei test o quando l'app gira su una cartella dati temporanea (`LOOKAHEAD_DATA_DIR` /
//! `LOOKAHEAD_FOTO`) il portachiavi vero non si tocca mai, per non sovrascrivere l'account
//! reale dell'utente.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::SyncError;

const SERVICE: &str = "it.lookahead.app";
const ENTRY: &str = "supabase_session";

/// Token di sessione restituiti da Supabase Auth.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTokens {
    pub access_token: String,
    pub refresh_token: String,
    /// Scadenza dell'`access_token` in secondi Unix.
    pub expires_at: i64,
    pub user_id: Uuid,
    pub email: String,
}

impl SessionTokens {
    /// Vero se l'`access_token` scade entro `margin_secs` secondi.
    pub fn is_expiring(&self, now_secs: i64, margin_secs: i64) -> bool {
        self.expires_at <= now_secs + margin_secs
    }
}

/// Dove vengono salvati i token tra un avvio e l'altro.
pub trait TokenStore: Send + Sync {
    fn load(&self) -> Result<Option<SessionTokens>, SyncError>;
    fn save(&self, tokens: &SessionTokens) -> Result<(), SyncError>;
    fn clear(&self) -> Result<(), SyncError>;
}

/// Portachiavi del sistema operativo (su Windows: Credential Manager).
pub struct OsKeyringStore {
    service: String,
    entry: String,
}

impl Default for OsKeyringStore {
    fn default() -> Self {
        OsKeyringStore {
            service: SERVICE.to_owned(),
            entry: ENTRY.to_owned(),
        }
    }
}

impl OsKeyringStore {
    /// Portachiavi reale quando l'app gira normalmente; in memoria se `LOOKAHEAD_DATA_DIR` o
    /// `LOOKAHEAD_FOTO` sono impostate (così prove e schermate non toccano mai l'account vero).
    pub fn auto() -> Box<dyn TokenStore> {
        let isolated = std::env::var_os("LOOKAHEAD_DATA_DIR").is_some()
            || std::env::var_os("LOOKAHEAD_FOTO").is_some();
        if isolated {
            Box::new(MemoryTokenStore::default())
        } else {
            Box::new(OsKeyringStore::default())
        }
    }
}

#[cfg(windows)]
impl TokenStore for OsKeyringStore {
    fn load(&self) -> Result<Option<SessionTokens>, SyncError> {
        let entry = keyring::Entry::new(&self.service, &self.entry)
            .map_err(|e| SyncError::Keyring(e.to_string()))?;
        match entry.get_password() {
            Ok(text) => {
                let tokens = serde_json::from_str(&text)
                    .map_err(|e| SyncError::Keyring(e.to_string()))?;
                Ok(Some(tokens))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SyncError::Keyring(e.to_string())),
        }
    }

    fn save(&self, tokens: &SessionTokens) -> Result<(), SyncError> {
        let entry = keyring::Entry::new(&self.service, &self.entry)
            .map_err(|e| SyncError::Keyring(e.to_string()))?;
        let text = serde_json::to_string(tokens)
            .map_err(|e| SyncError::Keyring(e.to_string()))?;
        entry.set_password(&text).map_err(|e| SyncError::Keyring(e.to_string()))
    }

    fn clear(&self) -> Result<(), SyncError> {
        let entry = keyring::Entry::new(&self.service, &self.entry)
            .map_err(|e| SyncError::Keyring(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(SyncError::Keyring(e.to_string())),
        }
    }
}

#[cfg(not(windows))]
impl TokenStore for OsKeyringStore {
    fn load(&self) -> Result<Option<SessionTokens>, SyncError> {
        Ok(None)
    }
    fn save(&self, _tokens: &SessionTokens) -> Result<(), SyncError> {
        Ok(())
    }
    fn clear(&self) -> Result<(), SyncError> {
        Ok(())
    }
}

/// Archivio in memoria per test e sessioni isolate.
#[derive(Default)]
pub struct MemoryTokenStore {
    inner: std::sync::Mutex<Option<SessionTokens>>,
}

impl TokenStore for MemoryTokenStore {
    fn load(&self) -> Result<Option<SessionTokens>, SyncError> {
        Ok(self.inner.lock().unwrap().clone())
    }
    fn save(&self, tokens: &SessionTokens) -> Result<(), SyncError> {
        *self.inner.lock().unwrap() = Some(tokens.clone());
        Ok(())
    }
    fn clear(&self) -> Result<(), SyncError> {
        *self.inner.lock().unwrap() = None;
        Ok(())
    }
}
