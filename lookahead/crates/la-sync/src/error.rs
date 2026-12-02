//! Errori di autenticazione e sincronizzazione, tradotti in italiano e inglese.

use std::fmt;

use la_core::model::Lang;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    Network(String),
    InvalidCredentials,
    EmailNotConfirmed,
    EmailAlreadyRegistered,
    /// Indirizzo scritto male, oppure rifiutato da Supabase (dominio senza posta, casella che
    /// non esiste o che ha già fatto rimbalzare dei messaggi).
    InvalidEmail,
    /// Il servizio email predefinito di Supabase scrive solo ai membri del progetto: per tutti
    /// gli altri serve un SMTP proprio.
    EmailNotAuthorized,
    WeakPassword,
    InvalidOtp,
    RateLimited,
    Unauthorized,
    /// L'account è stato eliminato (per esempio da un altro dispositivo).
    AccountDeleted,
    /// Provider Google spento nel progetto Supabase.
    OAuthProviderDisabled,
    /// L'utente ha rifiutato l'accesso nella pagina di Google.
    OAuthDenied,
    /// Nessun ritorno dal browser in tempo.
    OAuthTimeout,
    UpdateRequired { min_version: String },
    InvalidInput(String),
    Server(String),
    Db(String),
    Keyring(String),
}

impl SyncError {
    /// Messaggio leggibile per l'interfaccia.
    pub fn message(&self, lang: Lang) -> String {
        let it = lang == Lang::It;
        match self {
            SyncError::Network(_) => {
                if it { "Nessuna connessione al server. I tuoi dati restano al sicuro su questo dispositivo." }
                else { "Could not reach the server. Your data stays safe on this device." }.to_owned()
            }
            SyncError::InvalidCredentials => {
                if it { "Email o password non corrette." } else { "Incorrect email or password." }.to_owned()
            }
            SyncError::EmailNotConfirmed => {
                if it { "Conferma prima l'email con il codice a 6 cifre ricevuto." }
                else { "Confirm your email first with the 6-digit code you received." }.to_owned()
            }
            SyncError::EmailAlreadyRegistered => {
                if it { "Esiste già un account con questa email. Prova ad accedere." }
                else { "An account with this email already exists. Try signing in." }.to_owned()
            }
            SyncError::InvalidEmail => {
                if it { "Indirizzo email non valido: controlla che sia scritto giusto e che la casella esista." }
                else { "Invalid email address: check the spelling and that the mailbox exists." }.to_owned()
            }
            SyncError::EmailNotAuthorized => {
                if it { "Per ora non possiamo inviare email a questo indirizzo. Riprova più tardi o usa un'altra email." }
                else { "We can't send email to this address yet. Try again later or use another email." }.to_owned()
            }
            SyncError::WeakPassword => {
                if it { "La password deve avere almeno 6 caratteri." } else { "Password must be at least 6 characters." }.to_owned()
            }
            SyncError::InvalidOtp => {
                if it { "Codice non valido o scaduto. Richiedine uno nuovo." }
                else { "Invalid or expired code. Request a new one." }.to_owned()
            }
            SyncError::RateLimited => {
                if it { "Troppi tentativi ravvicinati. Attendi un minuto e riprova." }
                else { "Too many attempts. Wait a minute and try again." }.to_owned()
            }
            SyncError::Unauthorized => {
                if it { "Sessione scaduta: accedi di nuovo per sincronizzare." }
                else { "Session expired: sign in again to sync." }.to_owned()
            }
            SyncError::AccountDeleted => {
                if it { "Questo account è stato eliminato. I dati su questo dispositivo restano intatti." }
                else { "This account has been deleted. Your local data on this device was kept." }.to_owned()
            }
            SyncError::OAuthProviderDisabled => {
                if it { "L'accesso con Google non è ancora attivo. Per ora usa email e password." }
                else { "Google sign-in isn't available yet. Use email and password for now." }.to_owned()
            }
            SyncError::OAuthDenied => {
                if it { "Accesso con Google annullato." } else { "Google sign-in was cancelled." }.to_owned()
            }
            SyncError::OAuthTimeout => {
                if it { "Nessuna risposta dal browser. Riprova l'accesso con Google." }
                else { "No response from the browser. Try signing in with Google again." }.to_owned()
            }
            SyncError::UpdateRequired { min_version } => {
                if it { format!("Aggiorna Look Ahead alla versione {min_version} o successiva per continuare a sincronizzare.") }
                else { format!("Update Look Ahead to version {min_version} or newer to keep syncing.") }
            }
            SyncError::InvalidInput(msg) => msg.clone(),
            SyncError::Server(msg) => {
                if it { format!("Errore del server: {msg}") } else { format!("Server error: {msg}") }
            }
            SyncError::Db(msg) => {
                if it { format!("Errore del database locale: {msg}") } else { format!("Local database error: {msg}") }
            }
            SyncError::Keyring(msg) => {
                if it { format!("Impossibile salvare la sessione nel portachiavi: {msg}") }
                else { format!("Could not save session to system keyring: {msg}") }
            }
        }
    }

    /// Vero se l'errore è transitorio di rete (in background non disturba l'utente).
    pub fn is_offline(&self) -> bool {
        matches!(self, SyncError::Network(_))
    }

    /// Traduce una risposta HTTP d'errore di Supabase Auth / PostgREST.
    pub fn from_http(status: u16, body: &str) -> SyncError {
        let json: Option<Value> = serde_json::from_str(body).ok();
        let code = json
            .as_ref()
            .and_then(|v| v.get("error_code").or_else(|| v.get("code")).and_then(Value::as_str))
            .unwrap_or_default()
            .to_ascii_lowercase();
        let msg = json
            .as_ref()
            .and_then(|v| {
                v.get("msg")
                    .or_else(|| v.get("message"))
                    .or_else(|| v.get("error_description"))
                    .or_else(|| v.get("error"))
                    .and_then(Value::as_str)
            })
            .unwrap_or(body.trim())
            .to_owned();
        let lower = msg.to_ascii_lowercase();

        if status == 429 || code.contains("rate_limit") || lower.contains("rate limit") {
            return SyncError::RateLimited;
        }
        if code == "email_not_confirmed" || lower.contains("email not confirmed") {
            return SyncError::EmailNotConfirmed;
        }
        if code == "user_already_exists"
            || code == "email_exists"
            || lower.contains("already registered")
            || (lower.contains("user") && lower.contains("already exists"))
        {
            return SyncError::EmailAlreadyRegistered;
        }
        if code == "email_address_not_authorized"
            || (lower.contains("email") && lower.contains("not authorized"))
        {
            return SyncError::EmailNotAuthorized;
        }
        if code == "email_address_invalid"
            || (code == "validation_failed" && lower.contains("email"))
            || lower.contains("unable to validate email")
            || (lower.contains("email address") && lower.contains("is invalid"))
        {
            return SyncError::InvalidEmail;
        }
        if code == "weak_password"
            || lower.contains("password should be at least")
            || lower.contains("weak password")
        {
            return SyncError::WeakPassword;
        }
        if code == "invalid_credentials" || lower.contains("invalid login credentials") {
            return SyncError::InvalidCredentials;
        }
        if lower == "account_deleted"
            || lower.contains("user from sub claim in jwt does not exist")
        {
            return SyncError::AccountDeleted;
        }
        if code == "pt401"
            || code == "refresh_token_not_found"
            || code == "invalid_jwt"
            || lower.contains("jwt expired")
            || lower.contains("refresh token")
            || (status == 401 && code != "otp_expired")
            || (status == 403 && code == "42501" && lower == "unauthorized")
        {
            return SyncError::Unauthorized;
        }
        if code == "otp_expired"
            || code == "otp_disabled"
            || lower.contains("invalid otp")
            || (lower.contains("otp") && lower.contains("expired"))
            || (status == 403 && lower.contains("expired or is invalid"))
        {
            return SyncError::InvalidOtp;
        }
        SyncError::Server(if msg.is_empty() { format!("HTTP {status}") } else { msg })
    }
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message(Lang::En))
    }
}

impl std::error::Error for SyncError {}

impl From<la_store::db::DbError> for SyncError {
    fn from(e: la_store::db::DbError) -> Self {
        SyncError::Db(e.to_string())
    }
}
