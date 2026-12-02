//! Client HTTP verso Supabase Auth, PostgREST RPC, Storage e Edge Functions.
//!
//! Usa `ureq` (sincrono, su un thread dedicato in background) con `rustls`: binario piccolo e
//! nessun runtime asincrono pesante. L'accesso con Google (PKCE) è in `google.rs`.

use std::time::Duration;

use serde_json::{Value, json};
use ureq::Agent;
use uuid::Uuid;

use crate::config::SupabaseConfig;
use crate::error::SyncError;
use crate::token::SessionTokens;

/// Esito della registrazione con email e password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignUpOut {
    /// Conferma email attiva: l'utente deve inserire il codice a 6 cifre ricevuto via email.
    NeedsConfirmation { email: String },
    /// Registrazione già confermata e sessione attiva.
    SignedIn(SessionTokens),
}

pub struct SupabaseClient {
    config: SupabaseConfig,
    agent: Agent,
}

impl SupabaseClient {
    pub fn new(config: SupabaseConfig) -> SupabaseClient {
        let agent = Agent::new_with_config(
            Agent::config_builder()
                .timeout_connect(Some(Duration::from_secs(10)))
                .timeout_global(Some(Duration::from_secs(30)))
                .http_status_as_error(false)
                .build(),
        );
        SupabaseClient { config, agent }
    }

    pub fn config(&self) -> &SupabaseConfig {
        &self.config
    }

    pub(crate) fn agent(&self) -> &Agent {
        &self.agent
    }

    pub(crate) fn post_json_pub(&self, path: &str, body: &Value) -> Result<Value, SyncError> {
        self.post_json(path, None, body)
    }

    // -- Autenticazione (email + password + codice OTP a 6 cifre) -------------------------------

    /// Registra un nuovo account con email e password.
    pub fn sign_up(&self, email: &str, password: &str) -> Result<SignUpOut, SyncError> {
        let email = normalize_email(email)?;
        if password_too_short(password) {
            return Err(SyncError::WeakPassword);
        }
        let body = json!({ "email": email, "password": password });
        let data = self.post_json("/auth/v1/signup", None, &body)?;
        // Con "Confirm email" attivo, se l'email esiste già Supabase risponde 200 con identities=[]
        if let Some(identities) = data.get("identities").and_then(Value::as_array) {
            if identities.is_empty() && data.get("access_token").is_none() {
                return Err(SyncError::EmailAlreadyRegistered);
            }
        }
        if data.get("access_token").and_then(Value::as_str).is_some() {
            Ok(SignUpOut::SignedIn(parse_tokens(&data, &email)?))
        } else {
            Ok(SignUpOut::NeedsConfirmation { email })
        }
    }

    /// Conferma la registrazione inserendo il codice a 6 cifre ricevuto per email.
    pub fn verify_signup_otp(&self, email: &str, code: &str) -> Result<SessionTokens, SyncError> {
        let email = normalize_email(email)?;
        let token = clean_otp(code)?;
        let body = json!({ "type": "signup", "email": email, "token": token });
        let data = self.post_json("/auth/v1/verify", None, &body)?;
        parse_tokens(&data, &email)
    }

    /// Invia nuovamente il codice a 6 cifre di conferma registrazione.
    pub fn resend_signup_otp(&self, email: &str) -> Result<(), SyncError> {
        let email = normalize_email(email)?;
        let body = json!({ "type": "signup", "email": email });
        self.post_json("/auth/v1/resend", None, &body)?;
        Ok(())
    }

    /// Accesso con email e password.
    pub fn sign_in(&self, email: &str, password: &str) -> Result<SessionTokens, SyncError> {
        let email = normalize_email(email)?;
        if password.is_empty() {
            return Err(SyncError::InvalidCredentials);
        }
        let body = json!({ "email": email, "password": password });
        let data = self.post_json("/auth/v1/token?grant_type=password", None, &body)?;
        parse_tokens(&data, &email)
    }

    /// Avvia il recupero password inviando un codice a 6 cifre all'email indicata.
    pub fn send_recovery_otp(&self, email: &str) -> Result<(), SyncError> {
        let email = normalize_email(email)?;
        let body = json!({ "email": email });
        self.post_json("/auth/v1/recover", None, &body)?;
        Ok(())
    }

    /// Verifica il codice a 6 cifre di recupero password e restituisce una sessione valida
    /// con cui chiamare [`update_password`](Self::update_password).
    pub fn verify_recovery_otp(&self, email: &str, code: &str) -> Result<SessionTokens, SyncError> {
        let email = normalize_email(email)?;
        let token = clean_otp(code)?;
        let body = json!({ "type": "recovery", "email": email, "token": token });
        let data = self.post_json("/auth/v1/verify", None, &body)?;
        parse_tokens(&data, &email)
    }

    /// Cambia la password dell'utente autenticato.
    pub fn update_password(&self, access_token: &str, new_password: &str) -> Result<(), SyncError> {
        if password_too_short(new_password) {
            return Err(SyncError::WeakPassword);
        }
        let body = json!({ "password": new_password });
        self.put_json("/auth/v1/user", access_token, &body)?;
        Ok(())
    }

    /// Rinnova `access_token` e `refresh_token` prima della scadenza.
    pub fn refresh(&self, refresh_token: &str, fallback_email: &str) -> Result<SessionTokens, SyncError> {
        let body = json!({ "refresh_token": refresh_token });
        let data = self.post_json("/auth/v1/token?grant_type=refresh_token", None, &body)?;
        parse_tokens(&data, fallback_email)
    }

    /// Chiude solo la sessione locale lato server (`scope=local`), senza revocare gli altri
    /// dispositivi; un errore di rete non impedisce di uscire localmente.
    pub fn sign_out(&self, access_token: &str) -> Result<(), SyncError> {
        let url = format!("{}/auth/v1/logout?scope=local", self.config.url);
        let resp = self
            .agent
            .post(&url)
            .header("apikey", &self.config.anon_key)
            .header("Authorization", &format!("Bearer {access_token}"))
            .send_empty()
            .map_err(|e| SyncError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        if status == 204 || (200..300).contains(&status) || status == 401 {
            Ok(())
        } else {
            let mut resp = resp;
            let body = resp.body_mut().read_to_string().unwrap_or_default();
            Err(SyncError::from_http(status, &body))
        }
    }

    /// Elimina definitivamente l'account e tutti i dati cloud (chiama l'Edge Function `delete-account`).
    pub fn delete_account(&self, access_token: &str) -> Result<(), SyncError> {
        self.post_json("/functions/v1/delete-account", Some(access_token), &json!({}))?;
        Ok(())
    }

    // -- RPC e Storage -------------------------------------------------------------------------

    /// Chiama una funzione RPC in `public` (`/rest/v1/rpc/<name>`).
    pub fn rpc(&self, access_token: &str, name: &str, body: &Value) -> Result<Value, SyncError> {
        self.post_json(&format!("/rest/v1/rpc/{name}"), Some(access_token), body)
    }

    /// Carica (o sovrascrive) un file nel bucket privato `avatars`.
    pub fn upload_avatar(&self, access_token: &str, path: &str, mime: &str, bytes: &[u8]) -> Result<(), SyncError> {
        let url = format!("{}/storage/v1/object/avatars/{path}", self.config.url);
        let mut resp = self
            .agent
            .post(&url)
            .header("apikey", &self.config.anon_key)
            .header("Authorization", &format!("Bearer {access_token}"))
            .header("Content-Type", mime)
            .header("x-upsert", "true")
            .send(bytes)
            .map_err(|e| SyncError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            Ok(())
        } else {
            let body = resp.body_mut().read_to_string().unwrap_or_default();
            Err(SyncError::from_http(status, &body))
        }
    }

    /// Scarica un file dal bucket privato `avatars`. `Ok(None)` se non esiste (404).
    pub fn download_avatar(&self, access_token: &str, path: &str) -> Result<Option<Vec<u8>>, SyncError> {
        let url = format!("{}/storage/v1/object/avatars/{path}", self.config.url);
        let mut resp = self
            .agent
            .get(&url)
            .header("apikey", &self.config.anon_key)
            .header("Authorization", &format!("Bearer {access_token}"))
            .call()
            .map_err(|e| SyncError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        if status == 404 || status == 400 {
            return Ok(None);
        }
        if (200..300).contains(&status) {
            let bytes = resp.body_mut().with_config().limit(3 * 1024 * 1024).read_to_vec().map_err(|e| SyncError::Network(e.to_string()))?;
            Ok(Some(bytes))
        } else {
            let body = resp.body_mut().read_to_string().unwrap_or_default();
            Err(SyncError::from_http(status, &body))
        }
    }

    /// Elimina un file dal bucket `avatars` (ignora 404).
    pub fn delete_avatar(&self, access_token: &str, path: &str) -> Result<(), SyncError> {
        if path.is_empty() {
            return Ok(());
        }
        let url = format!("{}/storage/v1/object/avatars/{path}", self.config.url);
        let mut resp = self
            .agent
            .delete(&url)
            .header("apikey", &self.config.anon_key)
            .header("Authorization", &format!("Bearer {access_token}"))
            .call()
            .map_err(|e| SyncError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) || status == 404 {
            Ok(())
        } else {
            let body = resp.body_mut().read_to_string().unwrap_or_default();
            Err(SyncError::from_http(status, &body))
        }
    }

    // -- helper HTTP ---------------------------------------------------------------------------

    fn post_json(&self, path: &str, bearer: Option<&str>, body: &Value) -> Result<Value, SyncError> {
        let url = format!("{}{path}", self.config.url);
        let mut req = self.agent.post(&url).header("apikey", &self.config.anon_key);
        if let Some(tok) = bearer {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        let mut resp = req.send_json(body).map_err(|e| SyncError::Network(e.to_string()))?;
        read_json_response(&mut resp)
    }

    fn put_json(&self, path: &str, bearer: &str, body: &Value) -> Result<Value, SyncError> {
        let url = format!("{}{path}", self.config.url);
        let mut resp = self
            .agent
            .put(&url)
            .header("apikey", &self.config.anon_key)
            .header("Authorization", &format!("Bearer {bearer}"))
            .send_json(body)
            .map_err(|e| SyncError::Network(e.to_string()))?;
        read_json_response(&mut resp)
    }
}

fn read_json_response(resp: &mut ureq::http::Response<ureq::Body>) -> Result<Value, SyncError> {
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| SyncError::Network(e.to_string()))?;
    if !(200..300).contains(&status) {
        return Err(SyncError::from_http(status, &text));
    }
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| SyncError::Server(format!("JSON non valido: {e}")))
}

/// Pulisce l'email scritta o incollata: toglie spazi e caratteri invisibili (spazi a larghezza
/// zero, BOM, segni di direzione che arrivano copiando da pagine web o chat), poi controlla la
/// forma. Senza questa pulizia un carattere invisibile passava il controllo locale e Supabase
/// rifiutava l'indirizzo come non valido.
pub(crate) fn normalize_email(raw: &str) -> Result<String, SyncError> {
    let email: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control() && !is_invisible(*c))
        .collect::<String>()
        .to_lowercase();
    let ok = email.split_once('@').is_some_and(|(locale, dominio)| {
        !locale.is_empty()
            && !dominio.contains('@')
            && dominio.contains('.')
            && !dominio.starts_with('.')
            && !dominio.ends_with('.')
            && !dominio.contains("..")
    });
    if !ok || !email.is_ascii() {
        return Err(SyncError::InvalidEmail);
    }
    Ok(email)
}

/// Caratteri di formato Unicode che non si vedono ma restano nel testo.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}')
}

/// Supabase misura la password in caratteri, non in byte.
fn password_too_short(password: &str) -> bool {
    password.chars().count() < 6
}

fn clean_otp(raw: &str) -> Result<String, SyncError> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    if digits.len() != 6 {
        return Err(SyncError::InvalidOtp);
    }
    Ok(digits)
}

pub(crate) fn parse_tokens(data: &Value, fallback_email: &str) -> Result<SessionTokens, SyncError> {
    let access_token = data
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| SyncError::Server("access_token mancante".to_owned()))?
        .to_owned();
    let refresh_token = data
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| SyncError::Server("refresh_token mancante".to_owned()))?
        .to_owned();
    let now_secs = chrono::Utc::now().timestamp();
    let expires_at = data
        .get("expires_at")
        .and_then(Value::as_i64)
        .or_else(|| data.get("expires_in").and_then(Value::as_i64).map(|d| now_secs + d))
        .unwrap_or(now_secs + 3600);
    let user = data.get("user").ok_or_else(|| SyncError::Server("utente mancante".to_owned()))?;
    let user_id = user
        .get("id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| SyncError::Server("user.id non valido".to_owned()))?;
    let email = user
        .get("email")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_email)
        .to_owned();
    Ok(SessionTokens {
        access_token,
        refresh_token,
        expires_at,
        user_id,
        email,
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    #[test]
    fn sign_out_chiama_logout_con_scope_local() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(String::new()));
        let captured_srv = captured.clone();

        let srv = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            *captured_srv.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
            let resp = "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        });

        let client = SupabaseClient::new(SupabaseConfig {
            url: format!("http://{addr}"),
            anon_key: "chiave-anon".into(),
            app_version: "0.1.0".into(),
        });
        client.sign_out("tok-sessione").unwrap();
        srv.join().unwrap();

        let req = captured.lock().unwrap();
        let first_line = req.lines().next().unwrap_or("");
        assert!(
            first_line.starts_with("POST /auth/v1/logout?scope=local "),
            "riga richiesta inattesa: {first_line}"
        );
        assert!(req.to_ascii_lowercase().contains("authorization: bearer tok-sessione"));
    }
}
