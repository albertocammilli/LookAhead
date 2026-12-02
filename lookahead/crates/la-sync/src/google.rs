//! Accesso con Google (OAuth 2.0 con PKCE) per l'app del PC.
//!
//! Il giro: l'app apre nel browser di sistema `/auth/v1/authorize?provider=google` di Supabase
//! con la sfida PKCE; Supabase passa da Google e poi rimanda il browser a un piccolo server HTTP
//! dell'app su `127.0.0.1` (porta scelta dal sistema, come chiede RFC 8252 per le app native) con
//! `?code=…`; l'app scambia il codice con i token (`grant_type=pkce`) mandando il verificatore,
//! che non è mai uscito dal PC. Così non serve registrare un protocollo `lookahead://` in Windows.
//!
//! Su Supabase: provider Google acceso e `http://127.0.0.1:*/**` tra gli indirizzi di ritorno.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use la_core::model::Lang;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::auth::{SupabaseClient, parse_tokens};
use crate::error::SyncError;
use crate::token::SessionTokens;

/// Percorso del ritorno sul server locale.
const PERCORSO: &str = "/callback";

/// Un accesso con Google avviato: il server locale in ascolto e il verificatore PKCE.
pub struct GoogleLogin {
    listener: TcpListener,
    verifier: String,
    /// La pagina da aprire nel browser.
    pub url: String,
}

/// Sfida PKCE per un accesso con Google con ritorno gestito dall'app (per esempio
/// `lookahead://callback` sul telefono), senza server HTTP locale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GooglePkce {
    /// La pagina di Supabase/Google da aprire nel browser.
    pub url: String,
    /// Il verificatore segreto da tenere sul dispositivo fino al ritorno del codice.
    pub verifier: String,
}

/// Come è finita l'attesa del ritorno dal browser.
#[derive(Debug, PartialEq, Eq)]
pub enum EsitoGoogle {
    Codice(String),
    Annullato,
}

impl SupabaseClient {
    /// Vero se nel progetto Supabase il provider Google è acceso (`/auth/v1/settings`).
    pub fn google_enabled(&self) -> Result<bool, SyncError> {
        let url = format!("{}/auth/v1/settings", self.config().url);
        let mut resp = self.agent().get(&url).header("apikey", &self.config().anon_key).call().map_err(|e| SyncError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().map_err(|e| SyncError::Network(e.to_string()))?;
        if !(200..300).contains(&status) {
            return Err(SyncError::from_http(status, &text));
        }
        let data: Value = serde_json::from_str(&text).map_err(|e| SyncError::Server(format!("JSON non valido: {e}")))?;
        Ok(data.pointer("/external/google").and_then(Value::as_bool).unwrap_or(false))
    }

    /// Prepara la sfida PKCE e la pagina di Google da aprire nel browser, con ritorno su `redirect_to`.
    pub fn google_pkce(&self, redirect_to: &str) -> Result<GooglePkce, SyncError> {
        let verifier = nuovo_verificatore()?;
        let url = authorize_url(&self.config().url, redirect_to, &sfida(&verifier));
        Ok(GooglePkce { url, verifier })
    }

    /// Apre il server locale e prepara la pagina di Google da aprire nel browser.
    pub fn google_start(&self) -> Result<GoogleLogin, SyncError> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| SyncError::Network(e.to_string()))?;
        let porta = listener.local_addr().map_err(|e| SyncError::Network(e.to_string()))?.port();
        let pkce = self.google_pkce(&format!("http://127.0.0.1:{porta}{PERCORSO}"))?;
        Ok(GoogleLogin { listener, verifier: pkce.verifier, url: pkce.url })
    }

    /// Scambia un codice di ritorno PKCE con i token della sessione usando il `verifier` salvato.
    pub fn exchange_pkce_code(&self, verifier: &str, codice: &str) -> Result<SessionTokens, SyncError> {
        let body = json!({ "auth_code": codice, "code_verifier": verifier });
        let data = self.post_json_pub("/auth/v1/token?grant_type=pkce", &body)?;
        parse_tokens(&data, "")
    }

    /// Scambia il codice del ritorno con i token della sessione.
    pub fn exchange_pkce(&self, login: &GoogleLogin, codice: &str) -> Result<SessionTokens, SyncError> {
        self.exchange_pkce_code(&login.verifier, codice)
    }
}

impl GoogleLogin {
    /// Aspetta il ritorno dal browser finché arriva, `annulla` diventa vero o passa `scadenza`.
    /// Al browser risponde con una pagina breve nella lingua dell'app.
    pub fn attendi(&self, annulla: &AtomicBool, scadenza: Duration, lang: Lang) -> Result<EsitoGoogle, SyncError> {
        self.listener.set_nonblocking(true).map_err(|e| SyncError::Network(e.to_string()))?;
        let inizio = Instant::now();
        loop {
            if annulla.load(Ordering::Relaxed) {
                return Ok(EsitoGoogle::Annullato);
            }
            if inizio.elapsed() >= scadenza {
                return Err(SyncError::OAuthTimeout);
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(esito) = servi(stream, lang) {
                        return esito.map(EsitoGoogle::Codice);
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
                Err(e) => return Err(SyncError::Network(e.to_string())),
            }
        }
    }
}

/// Serve una richiesta del browser. `None` = non era il ritorno (favicon, pagina ricaricata
/// senza parametri): si continua ad aspettare.
fn servi(mut stream: TcpStream, lang: Lang) -> Option<Result<String, SyncError>> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::with_capacity(2048);
    let mut pezzo = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16 * 1024 {
        match stream.read(&mut pezzo) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&pezzo[..n]),
        }
    }
    let richiesta = String::from_utf8_lossy(&buf);
    let destinazione = richiesta.lines().next().and_then(|r| r.split_whitespace().nth(1)).unwrap_or("");
    let (percorso, query) = destinazione.split_once('?').unwrap_or((destinazione, ""));
    if percorso != PERCORSO {
        rispondi(&mut stream, "404 Not Found", "");
        return None;
    }
    let ritorno = leggi_ritorno(query);
    let it = lang == Lang::It;
    match &ritorno {
        Some(Ok(_)) => rispondi(
            &mut stream,
            "200 OK",
            &pagina(
                if it { "Accesso ricevuto" } else { "Sign-in received" },
                if it {
                    "Torna a Look Ahead per completare l'accesso. Puoi chiudere questa scheda."
                } else {
                    "Go back to Look Ahead to finish signing in. You can close this tab."
                },
                "",
            ),
        ),
        Some(Err(_)) => rispondi(
            &mut stream,
            "200 OK",
            &pagina(
                if it { "Accesso non riuscito" } else { "Sign-in failed" },
                if it { "Torna a Look Ahead per riprovare." } else { "Go back to Look Ahead to try again." },
                "",
            ),
        ),
        // Senza parametri: se Supabase ha messo l'errore dopo `#` (il browser non lo manda),
        // la pagina lo ripassa come query.
        None => rispondi(
            &mut stream,
            "200 OK",
            &pagina(
                "Look Ahead",
                if it { "In attesa dell'accesso…" } else { "Waiting for sign-in…" },
                "<script>if(location.hash.length>1){location.replace(location.pathname+'?'+location.hash.slice(1))}</script>",
            ),
        ),
    }
    ritorno
}

/// Legge il codice o l'errore da un URL intero di ritorno (`lookahead://callback?code=…`, oppure
/// `#error=…` se Supabase ha messo l'errore nel frammento). `None` se mancano entrambi.
pub fn leggi_ritorno_url(url: &str) -> Option<Result<String, SyncError>> {
    let (senza_hash, hash) = url.split_once('#').unwrap_or((url, ""));
    let query = senza_hash.split_once('?').map(|(_, q)| q).unwrap_or("");
    leggi_ritorno(query).or_else(|| leggi_ritorno(hash))
}

/// Il codice o l'errore del ritorno; `None` se la query non ha né l'uno né l'altro.
fn leggi_ritorno(query: &str) -> Option<Result<String, SyncError>> {
    let mut codice = None;
    let mut errore = None;
    let mut descrizione = String::new();
    for coppia in query.split('&') {
        let (k, v) = coppia.split_once('=').unwrap_or((coppia, ""));
        match k {
            "code" => codice = Some(decodifica(v)),
            "error" => errore = Some(decodifica(v)),
            "error_description" => descrizione = decodifica(v),
            _ => {}
        }
    }
    if let Some(c) = codice.filter(|c| !c.is_empty()) {
        return Some(Ok(c));
    }
    let errore = errore?;
    Some(Err(if errore == "access_denied" && !descrizione.to_ascii_lowercase().contains("provider") {
        SyncError::OAuthDenied
    } else if descrizione.to_ascii_lowercase().contains("not enabled") {
        SyncError::OAuthProviderDisabled
    } else {
        SyncError::Server(if descrizione.is_empty() { errore } else { descrizione })
    }))
}

fn rispondi(stream: &mut TcpStream, stato: &str, html: &str) {
    let risposta = format!(
        "HTTP/1.1 {stato}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(risposta.as_bytes());
    let _ = stream.flush();
}

fn pagina(titolo: &str, testo: &str, script: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{titolo}</title>\
<style>body{{margin:0;height:100vh;display:grid;place-items:center;background:#111214;color:#e8e8ea;font:16px 'Segoe UI',system-ui,sans-serif}}\
main{{text-align:center}}h1{{font-size:22px;font-weight:600;margin:0 0 8px}}p{{margin:0;color:#9a9ba1}}</style></head>\
<body><main><h1>{titolo}</h1><p>{testo}</p></main>{script}</body></html>"
    )
}

/// Verificatore PKCE: 32 byte casuali in base64url (43 caratteri, RFC 7636).
fn nuovo_verificatore() -> Result<String, SyncError> {
    let mut byte = [0u8; 32];
    getrandom::fill(&mut byte).map_err(|e| SyncError::Server(format!("numeri casuali: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(byte))
}

/// Sfida PKCE `S256`: base64url dello SHA-256 del verificatore.
fn sfida(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn authorize_url(base: &str, ritorno: &str, sfida: &str) -> String {
    format!(
        "{base}/auth/v1/authorize?provider=google&redirect_to={}&code_challenge={sfida}&code_challenge_method=s256&prompt=select_account",
        codifica(ritorno)
    )
}

/// Codifica percentuale di un valore di query (tutto tranne i caratteri non riservati).
fn codifica(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decodifica percentuale di un valore di query (`+` = spazio).
fn decodifica(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => match (b.get(i + 1).and_then(|c| (*c as char).to_digit(16)), b.get(i + 2).and_then(|c| (*c as char).to_digit(16))) {
                (Some(alto), Some(basso)) => {
                    out.push((alto * 16 + basso) as u8);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfida_pkce_come_rfc_7636() {
        // esempio dell'appendice B della RFC 7636
        assert_eq!(sfida("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let v = nuovo_verificatore().unwrap();
        assert_eq!(v.len(), 43);
        assert_ne!(v, nuovo_verificatore().unwrap());
    }

    #[test]
    fn indirizzo_di_google() {
        let url = authorize_url("https://x.supabase.co", "http://127.0.0.1:5000/callback", "abc");
        assert_eq!(
            url,
            "https://x.supabase.co/auth/v1/authorize?provider=google&redirect_to=http%3A%2F%2F127.0.0.1%3A5000%2Fcallback&code_challenge=abc&code_challenge_method=s256&prompt=select_account"
        );
    }

    #[test]
    fn ritorno_letto() {
        assert_eq!(leggi_ritorno("code=ab%2Dc&state=1"), Some(Ok("ab-c".into())));
        assert_eq!(leggi_ritorno(""), None);
        assert_eq!(leggi_ritorno("foo=1"), None);
        assert_eq!(leggi_ritorno("error=access_denied&error_description=The+user+denied"), Some(Err(SyncError::OAuthDenied)));
        assert_eq!(
            leggi_ritorno("error=validation_failed&error_description=Unsupported+provider%3A+provider+is+not+enabled"),
            Some(Err(SyncError::OAuthProviderDisabled))
        );
        assert_eq!(decodifica("a%20b%zz%4"), "a b%zz%4");
    }

    #[test]
    fn ritorno_da_url_deep_link() {
        assert_eq!(leggi_ritorno_url("lookahead://callback?code=xyz-123#"), Some(Ok("xyz-123".into())));
        assert_eq!(
            leggi_ritorno_url("lookahead://callback#error=access_denied&error_description=User+cancelled"),
            Some(Err(SyncError::OAuthDenied))
        );
        assert_eq!(
            leggi_ritorno_url("lookahead://callback?error=server_error&error_description=provider+is+not+enabled"),
            Some(Err(SyncError::OAuthProviderDisabled))
        );
        assert_eq!(leggi_ritorno_url("lookahead://callback"), None);

        let client = SupabaseClient::new(crate::SupabaseConfig::default());
        let pkce = client.google_pkce("lookahead://callback").unwrap();
        assert_eq!(pkce.verifier.len(), 43);
        assert!(pkce.url.contains("provider=google"));
        assert!(pkce.url.contains("redirect_to=lookahead%3A%2F%2Fcallback"));
        assert!(pkce.url.contains(&format!("code_challenge={}", sfida(&pkce.verifier))));
        assert!(pkce.url.contains("prompt=select_account"));
    }

    #[test]
    fn giro_con_il_browser_finto() {
        let client = SupabaseClient::new(crate::SupabaseConfig::default());
        let login = client.google_start().unwrap();
        let ritorno = login.url.split("redirect_to=").nth(1).unwrap().split('&').next().unwrap();
        let ritorno = decodifica(ritorno);
        let indirizzo = ritorno.trim_start_matches("http://").split('/').next().unwrap().to_owned();
        let browser = std::thread::spawn(move || {
            let chiedi = |percorso: &str| {
                let mut s = TcpStream::connect(&indirizzo).unwrap();
                write!(s, "GET {percorso} HTTP/1.1\r\nHost: {indirizzo}\r\n\r\n").unwrap();
                let mut r = String::new();
                let _ = s.read_to_string(&mut r);
                r
            };
            let favicon = chiedi("/favicon.ico");
            let vuota = chiedi("/callback");
            let fatta = chiedi("/callback?code=XYZ");
            (favicon, vuota, fatta)
        });
        let esito = login.attendi(&AtomicBool::new(false), Duration::from_secs(10), Lang::It).unwrap();
        assert_eq!(esito, EsitoGoogle::Codice("XYZ".into()));
        let (favicon, vuota, fatta) = browser.join().unwrap();
        assert!(favicon.starts_with("HTTP/1.1 404"));
        assert!(vuota.contains("location.hash"));
        assert!(fatta.contains("Accesso ricevuto"));
        assert!(fatta.contains("Torna a Look Ahead per completare l'accesso. Puoi chiudere questa scheda."));
        assert!(!fatta.contains("Accesso completato"));
    }

    #[test]
    fn attesa_annullata_e_scaduta() {
        let client = SupabaseClient::new(crate::SupabaseConfig::default());
        let login = client.google_start().unwrap();
        assert_eq!(login.attendi(&AtomicBool::new(true), Duration::from_secs(10), Lang::En).unwrap(), EsitoGoogle::Annullato);
        assert_eq!(login.attendi(&AtomicBool::new(false), Duration::from_millis(150), Lang::En), Err(SyncError::OAuthTimeout));
    }
}
