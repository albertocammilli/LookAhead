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
    /// JWT a breve scadenza: resta solo in memoria, non si salva nel portachiavi (su Windows il
    /// Credential Manager taglia a 2560 byte UTF-16 e un JWT con i campi di Google supera il
    /// limite). Al riavvio `ensure_fresh_tokens` lo rinnova subito usando `refresh_token`.
    #[serde(default)]
    pub access_token: String,
    pub refresh_token: String,
    /// Scadenza dell'`access_token` in secondi Unix (`0` quando la sessione è stata appena letta
    /// dal portachiavi e va rinnovata).
    #[serde(default)]
    pub expires_at: i64,
    pub user_id: Uuid,
    pub email: String,
}

/// Forma compatta salvata nel portachiavi di sistema: senza l'`access_token` resta intorno ai
/// 150 caratteri (ben sotto i 1280 caratteri ASCII / 2560 byte UTF-16 di Windows Credential Manager)
/// qualunque siano i metadati OAuth dell'account.
#[derive(Serialize)]
struct StoredSession<'a> {
    refresh_token: &'a str,
    user_id: Uuid,
    email: &'a str,
}

pub(crate) fn serialize_for_keyring(tokens: &SessionTokens) -> Result<String, SyncError> {
    let compact = StoredSession {
        refresh_token: &tokens.refresh_token,
        user_id: tokens.user_id,
        email: &tokens.email,
    };
    serde_json::to_string(&compact).map_err(|e| SyncError::Keyring(e.to_string()))
}

pub(crate) fn deserialize_from_keyring(text: &str) -> Result<SessionTokens, SyncError> {
    serde_json::from_str(text).map_err(|e| SyncError::Keyring(e.to_string()))
}

impl SessionTokens {
    /// Vero se l'`access_token` manca o scade entro `margin_secs` secondi.
    pub fn is_expiring(&self, now_secs: i64, margin_secs: i64) -> bool {
        self.access_token.is_empty() || self.expires_at <= now_secs + margin_secs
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
            Ok(text) => Ok(Some(deserialize_from_keyring(&text)?)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SyncError::Keyring(e.to_string())),
        }
    }

    fn save(&self, tokens: &SessionTokens) -> Result<(), SyncError> {
        let entry = keyring::Entry::new(&self.service, &self.entry)
            .map_err(|e| SyncError::Keyring(e.to_string()))?;
        let text = serialize_for_keyring(tokens)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salvataggio_compatto_resta_sotto_limite_windows() {
        let uid = Uuid::now_v7();
        let tokens = SessionTokens {
            // JWT molto lungo (es. account Google con metadati OAuth): non deve finire nel portachiavi
            access_token: "x".repeat(4000),
            refresh_token: "rt_abcdef123456".to_owned(),
            expires_at: 1_900_000_000,
            user_id: uid,
            email: "cuber.esempio@gmail.com".to_owned(),
        };
        let saved = serialize_for_keyring(&tokens).unwrap();
        // Limite Windows Credential Manager: 2560 byte in UTF-16 = 1280 caratteri BMP
        let utf16_bytes = saved.encode_utf16().count() * 2;
        assert!(utf16_bytes < 512, "payload portachiavi troppo grande: {utf16_bytes} byte UTF-16");
        assert!(!saved.contains(&tokens.access_token));

        let loaded = deserialize_from_keyring(&saved).unwrap();
        assert_eq!(loaded.refresh_token, tokens.refresh_token);
        assert_eq!(loaded.user_id, uid);
        assert_eq!(loaded.email, tokens.email);
        assert!(loaded.access_token.is_empty());
        assert_eq!(loaded.expires_at, 0);
        assert!(loaded.is_expiring(0, 60));
    }

    #[test]
    fn compatibile_con_formato_precedente() {
        let uid = Uuid::now_v7();
        let vecchio = serde_json::to_string(&SessionTokens {
            access_token: "jwt.vecchio".to_owned(),
            refresh_token: "rt_vecchio".to_owned(),
            expires_at: 1_900_000_000,
            user_id: uid,
            email: "a@b.it".to_owned(),
        })
        .unwrap();
        let loaded = deserialize_from_keyring(&vecchio).unwrap();
        assert_eq!(loaded.access_token, "jwt.vecchio");
        assert_eq!(loaded.refresh_token, "rt_vecchio");
        assert_eq!(loaded.expires_at, 1_900_000_000);
        assert!(!loaded.is_expiring(1_800_000_000, 60));
    }
}
