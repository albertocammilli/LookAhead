//! Controllo e download degli aggiornamenti da GitHub Releases.
//!
//! Interroga `GET /repos/<owner>/<repo>/releases/latest` sul repository pubblico di LookAhead,
//! confronta il tag con la versione installata e, se disponibile, scarica il file della propria
//! piattaforma ([`Package`]: `LookAhead-Setup.exe` o l'APK) verificandone l'impronta SHA-256 prima
//! di avviarlo.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use la_core::model::Lang;
use serde_json::Value;
use ureq::Agent;

use crate::config::version_below;
use crate::engine::sha256_hex;

/// Repository GitHub pubblico predefinito (sovrascrivibile con `LOOKAHEAD_UPDATE_REPO`).
pub const DEFAULT_GITHUB_REPO: &str = "albertocammilli/LookAhead";

/// Quale file della release serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    /// `LookAhead-Setup.exe`, per Windows.
    Installer,
    /// `LookAhead.apk`, per Android.
    Apk,
}

impl Package {
    fn extension(self) -> &'static str {
        match self {
            Package::Installer => "exe",
            Package::Apk => "apk",
        }
    }

    /// I primi byte del file: un exe comincia con "MZ", un APK è uno zip.
    fn magic(self) -> &'static [u8] {
        match self {
            Package::Installer => b"MZ",
            Package::Apk => b"PK\x03\x04",
        }
    }

    /// Quanto si aspetta al massimo il download, in secondi: il telefono può essere su una rete lenta.
    fn timeout(self) -> u64 {
        match self {
            Package::Installer => 180,
            Package::Apk => 900,
        }
    }
}

/// Informazioni su una nuova versione trovata su GitHub Releases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub page_url: String,
    pub installer_url: Option<String>,
    pub sha256: Option<String>,
}

/// Esito del controllo aggiornamenti.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate { current: String },
    Available(UpdateInfo),
}

pub fn update_repo() -> String {
    std::env::var("LOOKAHEAD_UPDATE_REPO")
        .ok()
        .map(|s| s.trim().trim_matches('/').to_owned())
        .filter(|s| s.contains('/'))
        .unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_owned())
}

fn http_agent(timeout_secs: u64) -> Agent {
    Agent::new_with_config(
        Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(timeout_secs)))
            .http_status_as_error(false)
            .build(),
    )
}

/// Controlla l'ultima release pubblicata su GitHub rispetto a `current_version` (app per Windows).
pub fn check_github_update(current_version: &str) -> Result<UpdateCheck, String> {
    check_github_update_for(current_version, Package::Installer)
}

/// Come [`check_github_update`], per il file di una piattaforma.
pub fn check_github_update_for(current_version: &str, package: Package) -> Result<UpdateCheck, String> {
    let repo = update_repo();
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let agent = http_agent(20);
    let mut resp = agent
        .get(&url)
        .header("User-Agent", &format!("LookAhead/{current_version}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    // Nessuna release ancora pubblicata: non è un errore, l'app è aggiornata
    if status == 404 {
        return Ok(UpdateCheck::UpToDate {
            current: current_version.to_owned(),
        });
    }
    let body = resp
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&status) {
        return Err(format!("GitHub HTTP {status}"));
    }
    let doc: Value = serde_json::from_str(&body).map_err(|e| format!("JSON non valido: {e}"))?;
    let mut check = parse_release_for(&doc, current_version, package)?;

    // Se l'asset non espone `digest`, legge l'eventuale file `.sha256` / `checksums.txt` allegato.
    // Se il file di checksum esiste nella release ma il download o la decodifica fallisce,
    // restituisce errore invece di saltare silenziosamente la verifica SHA-256.
    if let UpdateCheck::Available(ref mut info) = check {
        if info.sha256.is_none() && info.installer_url.is_some() {
            let asset_name = select_asset(&doc, package).map(|(n, _, _)| n);
            if let Some(sha_url) = find_sha256_asset_url(&doc, asset_name.as_deref()) {
                info.sha256 = Some(fetch_and_parse_sha256(
                    &agent,
                    &sha_url,
                    current_version,
                    asset_name.as_deref(),
                )?);
            }
        }
    }
    Ok(check)
}

/// Decodifica la risposta JSON di GitHub `/releases/latest` per l'app per Windows.
pub fn parse_github_release(doc: &Value, current_version: &str) -> Result<UpdateCheck, String> {
    parse_release_for(doc, current_version, Package::Installer)
}

/// Come [`parse_github_release`], per il file di una piattaforma. Una release senza APK (solo per
/// PC, o con l'APK non ancora caricato) sul telefono non si propone: non ci sarebbe niente da
/// installare.
pub fn parse_release_for(doc: &Value, current_version: &str, package: Package) -> Result<UpdateCheck, String> {
    let tag = doc
        .get("tag_name")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_start_matches('v').to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "tag_name mancante".to_owned())?;

    let asset = select_asset(doc, package);
    let nothing_to_install = package == Package::Apk && asset.as_ref().is_none_or(|(_, url, _)| url.is_none());
    if !version_below(current_version, &tag) || nothing_to_install {
        return Ok(UpdateCheck::UpToDate {
            current: current_version.to_owned(),
        });
    }

    let page_url = doc
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let notes = doc
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .chars()
        .take(600)
        .collect::<String>();

    let (installer_url, sha256) = match asset {
        Some((_, url, sha)) => (url, sha),
        None => (None, None),
    };

    Ok(UpdateCheck::Available(UpdateInfo {
        version: tag,
        notes,
        page_url,
        installer_url,
        sha256,
    }))
}

/// Nome, indirizzo e impronta del file di una piattaforma: tra più exe quello con "setup" nel nome.
fn select_asset(doc: &Value, package: Package) -> Option<(String, Option<String>, Option<String>)> {
    let assets = doc.get("assets")?.as_array()?;
    let mut chosen: Option<(String, Option<String>, Option<String>)> = None;
    for asset in assets {
        let name = asset.get("name").and_then(Value::as_str).unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(&format!(".{}", package.extension())) && (lower.contains("setup") || chosen.is_none()) {
            let url = asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let sha256 = asset
                .get("digest")
                .and_then(Value::as_str)
                .and_then(|d| d.strip_prefix("sha256:"))
                .and_then(parse_sha256_text);
            chosen = Some((name.to_owned(), url, sha256));
            if lower.contains("setup") {
                break;
            }
        }
    }
    chosen
}

fn find_sha256_asset_url(doc: &Value, installer_name: Option<&str>) -> Option<String> {
    let assets = doc.get("assets")?.as_array()?;
    let exact_sha = installer_name.map(|n| format!("{}.sha256", n.to_ascii_lowercase()));
    // l'impronta di un altro file della release (l'exe per chi cerca l'APK) non vale come ripiego
    let of_another = |sha: &str| {
        sha.strip_suffix(".sha256").is_some_and(|file| {
            assets.iter().any(|a| a.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(file)))
        })
    };
    let mut fallback: Option<String> = None;
    for asset in assets {
        let name = asset
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some(url) = asset.get("browser_download_url").and_then(Value::as_str) else {
            continue;
        };
        if exact_sha.as_deref() == Some(name.as_str()) {
            return Some(url.to_owned());
        }
        if fallback.is_none() && (name == "checksums.txt" || (name.ends_with(".sha256") && !of_another(&name))) {
            fallback = Some(url.to_owned());
        }
    }
    fallback
}

fn fetch_and_parse_sha256(
    agent: &Agent,
    sha_url: &str,
    current_version: &str,
    asset_name: Option<&str>,
) -> Result<String, String> {
    let mut resp = agent
        .get(sha_url)
        .header("User-Agent", &format!("LookAhead/{current_version}"))
        .call()
        .map_err(|e| format!("Impossibile scaricare il checksum SHA-256: {e}"))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Impossibile scaricare il checksum SHA-256 (HTTP {status})"));
    }
    let text = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .map_err(|e| format!("Impossibile leggere il checksum SHA-256: {e}"))?;
    parse_sha256_for_asset(&text, asset_name)
        .ok_or_else(|| "Checksum SHA-256 non trovato o non valido nel file della release.".to_owned())
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn basename_lower(path: &str) -> String {
    let cleaned = path.trim().trim_start_matches('*').trim_matches('"').trim();
    let base = cleaned.rsplit(['/', '\\']).next().unwrap_or(cleaned);
    base.to_ascii_lowercase()
}

fn parse_sha256_line(line: &str) -> Option<(String, Option<String>)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    // Formato BSD: `SHA256 (LookAhead-Setup.exe) = <64hex>`
    if let Some(rest) = trimmed.strip_prefix("SHA256 (").or_else(|| trimmed.strip_prefix("sha256 (")) {
        if let Some((file, hash_part)) = rest.split_once(") = ") {
            let hash = hash_part.trim().to_ascii_lowercase();
            if is_sha256_hex(&hash) {
                return Some((hash, Some(basename_lower(file))));
            }
        }
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let token = parts.next()?.trim().to_ascii_lowercase();
    if !is_sha256_hex(&token) {
        return None;
    }
    let file = parts
        .next()
        .map(basename_lower)
        .filter(|s| !s.is_empty());
    Some((token, file))
}

fn parse_sha256_text(text: &str) -> Option<String> {
    parse_sha256_for_asset(text, None)
}

/// Estrae lo SHA-256 associato ad `asset_name` da un file `.sha256` o `checksums.txt`.
/// Con più righe cerca la corrispondenza per nome file (senza percorso e case-insensitive);
/// se il file contiene una sola riga con un hash a 64 cifre esadecimali, usa quella come ripiego.
pub fn parse_sha256_for_asset(text: &str, asset_name: Option<&str>) -> Option<String> {
    let entries: Vec<(String, Option<String>)> = text.lines().filter_map(parse_sha256_line).collect();
    if let Some(target) = asset_name.map(basename_lower).filter(|s| !s.is_empty()) {
        if let Some((hash, _)) = entries
            .iter()
            .find(|(_, name)| name.as_deref() == Some(target.as_str()))
        {
            return Some(hash.clone());
        }
    }
    if entries.len() == 1 {
        return Some(entries[0].0.clone());
    }
    None
}

/// Scarica l'installer in `dest` (passando da `.tmp`) e, se `expected_sha256` è presente,
/// controlla che l'impronta SHA-256 coincida prima di restituire il percorso finale.
pub fn download_and_verify_installer(
    url: &str,
    expected_sha256: Option<&str>,
    dest: &Path,
) -> Result<PathBuf, String> {
    download_and_verify_installer_lang(url, expected_sha256, dest, Lang::It)
}

/// Come [`download_and_verify_installer`], con messaggi di errore nella lingua richiesta.
pub fn download_and_verify_installer_lang(
    url: &str,
    expected_sha256: Option<&str>,
    dest: &Path,
    lang: Lang,
) -> Result<PathBuf, String> {
    download_and_verify_package(Package::Installer, url, expected_sha256, dest, lang, &mut |_, _| true)
}

/// Scarica il file di una piattaforma in `dest` e lo controlla (tipo e SHA-256). `progress` riceve
/// i byte arrivati e il totale, se il server lo dice; con `false` il download si ferma.
pub fn download_and_verify_package(
    package: Package,
    url: &str,
    expected_sha256: Option<&str>,
    dest: &Path,
    lang: Lang,
    progress: &mut dyn FnMut(u64, Option<u64>) -> bool,
) -> Result<PathBuf, String> {
    let it = lang == Lang::It;
    let network = |e: &dyn std::fmt::Display| {
        if it {
            format!("Download non riuscito: controlla la connessione ({e}).")
        } else {
            format!("Download failed: check your connection ({e}).")
        }
    };
    let agent = http_agent(package.timeout());
    let mut resp = agent
        .get(url)
        .header("User-Agent", "LookAhead-Updater")
        .call()
        .map_err(|e| network(&e))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(if it {
            format!("Download fallito (HTTP {status})")
        } else {
            format!("Download failed (HTTP {status})")
        });
    }
    let total = resp.body().content_length();
    let mut reader = resp.body_mut().with_config().limit(128 * 1024 * 1024).reader();
    let mut bytes = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk).map_err(|e| network(&e))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        if !progress(bytes.len() as u64, total) {
            return Err(if it { "Download annullato.".to_owned() } else { "Download canceled.".to_owned() });
        }
    }
    if bytes.len() < 1024 || !bytes.starts_with(package.magic()) {
        return Err(match (package, it) {
            (Package::Installer, true) => "Il file scaricato non è un eseguibile Windows valido.",
            (Package::Installer, false) => "The downloaded file is not a valid Windows executable.",
            (Package::Apk, true) => "Il file scaricato non è un'app Android valida.",
            (Package::Apk, false) => "The downloaded file is not a valid Android app.",
        }
        .to_owned());
    }
    if let Some(expected) = expected_sha256 {
        let actual = sha256_hex(&bytes);
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(if it {
                "Controllo integrità SHA-256 non riuscito: file non valido.".to_owned()
            } else {
                "SHA-256 integrity check failed: invalid file.".to_owned()
            });
        }
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dest.with_extension(format!("{}.tmp", package.extension()));
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())?;
    Ok(dest.to_path_buf())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn release_github_piu_nuova_e_aggiornata() {
        let digest = "a".repeat(64);
        let doc = json!({
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/albertocammilli/LookAhead/releases/tag/v0.2.0",
            "body": "Nuove funzioni e correzioni.",
            "assets": [
                {
                    "name": "LookAhead-Setup.exe",
                    "browser_download_url": "https://example.com/LookAhead-Setup.exe",
                    "digest": format!("sha256:{digest}")
                }
            ]
        });
        match parse_github_release(&doc, "0.1.0").unwrap() {
            UpdateCheck::Available(info) => {
                assert_eq!(info.version, "0.2.0");
                assert_eq!(info.installer_url.as_deref(), Some("https://example.com/LookAhead-Setup.exe"));
                assert_eq!(info.sha256.as_deref(), Some(digest.as_str()));
                assert_eq!(info.notes, "Nuove funzioni e correzioni.");
            }
            other => panic!("atteso Available, ottenuto {other:?}"),
        }
        assert_eq!(
            parse_github_release(&doc, "0.2.0").unwrap(),
            UpdateCheck::UpToDate { current: "0.2.0".into() }
        );
        assert_eq!(
            parse_github_release(&doc, "0.3.0").unwrap(),
            UpdateCheck::UpToDate { current: "0.3.0".into() }
        );
    }

    #[test]
    fn release_con_quattro_numeri_proposta_a_chi_ha_i_primi_tre() {
        let doc = json!({
            "tag_name": "v0.2.5.1",
            "html_url": "https://github.com/albertocammilli/LookAhead/releases/tag/v0.2.5.1",
            "body": "",
            "assets": []
        });
        match parse_github_release(&doc, "0.2.5").unwrap() {
            UpdateCheck::Available(info) => assert_eq!(info.version, "0.2.5.1"),
            other => panic!("atteso Available, ottenuto {other:?}"),
        }
        assert_eq!(
            parse_github_release(&doc, "0.2.6").unwrap(),
            UpdateCheck::UpToDate { current: "0.2.6".into() }
        );
    }

    #[test]
    fn checksums_multiriga_trova_installer_sulla_seconda_riga() {
        let h_zip = "1".repeat(64);
        let h_exe = "2".repeat(64);
        let h_apk = "3".repeat(64);
        let checksums = format!(
            "{h_zip}  LookAhead-Portable.zip\n{h_exe} *dist/LookAhead-Setup.exe\n{h_apk}  lookahead.apk\n"
        );
        assert_eq!(
            parse_sha256_for_asset(&checksums, Some("LookAhead-Setup.exe")).as_deref(),
            Some(h_exe.as_str())
        );
        assert_eq!(
            parse_sha256_for_asset(&checksums, Some("lookahead-setup.exe")).as_deref(),
            Some(h_exe.as_str())
        );
        // Se nessuna riga corrisponde in un file multi-riga, NON si ripiega sulla prima riga
        assert_eq!(parse_sha256_for_asset(&checksums, Some("Altro.exe")), None);
        // File a riga singola senza nome file: ripiego consentito
        assert_eq!(
            parse_sha256_for_asset(&format!("{h_exe}\n"), Some("LookAhead-Setup.exe")).as_deref(),
            Some(h_exe.as_str())
        );
        // Formato BSD
        let bsd = format!("SHA256 (LookAhead-Setup.exe) = {h_exe}\n");
        assert_eq!(
            parse_sha256_for_asset(&bsd, Some("LookAhead-Setup.exe")).as_deref(),
            Some(h_exe.as_str())
        );
    }

    #[test]
    fn fetch_checksum_fallisce_su_errore_http_o_file_incompleto() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let h_zip = "a".repeat(64);
        let h_exe = "b".repeat(64);
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let h_zip_srv = h_zip.clone();
        let h_exe_srv = h_exe.clone();

        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                let target = head.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("");
                let (status, body) = match target {
                    "/ok" => ("200 OK", format!("{h_zip_srv}  other.zip\n{h_exe_srv}  LookAhead-Setup.exe\n")),
                    "/missing" => ("200 OK", format!("{h_zip_srv}  other.zip\n{h_exe_srv}  different.exe\n")),
                    _ => ("500 Internal Server Error", "errore".to_owned()),
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        let agent = http_agent(10);
        assert_eq!(
            fetch_and_parse_sha256(&agent, &format!("http://{addr}/ok"), "0.1.0", Some("LookAhead-Setup.exe")).unwrap(),
            h_exe
        );
        assert!(
            fetch_and_parse_sha256(&agent, &format!("http://{addr}/missing"), "0.1.0", Some("LookAhead-Setup.exe"))
                .is_err()
        );
        assert!(
            fetch_and_parse_sha256(&agent, &format!("http://{addr}/fail"), "0.1.0", Some("LookAhead-Setup.exe"))
                .is_err()
        );
    }

    #[test]
    fn download_installer_errori_localizzati_it_e_en() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let mut valid_exe = b"MZ".to_vec();
        valid_exe.resize(2048, 0x90);
        let valid_hash = sha256_hex(&valid_exe);

        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let valid_exe_srv = valid_exe.clone();

        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                let target = head.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("");
                let (status, body): (&str, Vec<u8>) = match target {
                    "/err" => ("502 Bad Gateway", b"bad gateway".to_vec()),
                    "/not-exe" => ("200 OK", b"<html>not an exe</html>".to_vec()),
                    "/exe" => ("200 OK", valid_exe_srv.clone()),
                    _ => ("404 Not Found", Vec::new()),
                };
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });

        let dir = std::env::temp_dir().join(format!("la-sync-upd-{}", uuid::Uuid::now_v7()));
        let dest = dir.join("LookAhead-Setup.exe");

        // HTTP error
        let err_it = download_and_verify_installer_lang(&format!("http://{addr}/err"), None, &dest, Lang::It).unwrap_err();
        let err_en = download_and_verify_installer_lang(&format!("http://{addr}/err"), None, &dest, Lang::En).unwrap_err();
        assert!(err_it.contains("Download fallito (HTTP 502)"), "{err_it}");
        assert!(err_en.contains("Download failed (HTTP 502)"), "{err_en}");

        // Non-MZ file
        let err_it = download_and_verify_installer_lang(&format!("http://{addr}/not-exe"), None, &dest, Lang::It).unwrap_err();
        let err_en = download_and_verify_installer_lang(&format!("http://{addr}/not-exe"), None, &dest, Lang::En).unwrap_err();
        assert!(err_it.contains("eseguibile Windows valido"), "{err_it}");
        assert!(err_en.contains("valid Windows executable"), "{err_en}");

        // SHA-256 mismatch
        let wrong_hash = "0".repeat(64);
        let err_it = download_and_verify_installer_lang(&format!("http://{addr}/exe"), Some(&wrong_hash), &dest, Lang::It).unwrap_err();
        let err_en = download_and_verify_installer_lang(&format!("http://{addr}/exe"), Some(&wrong_hash), &dest, Lang::En).unwrap_err();
        assert!(err_it.contains("Controllo integrità SHA-256"), "{err_it}");
        assert!(err_en.contains("SHA-256 integrity check failed"), "{err_en}");

        // Download valido + verifica SHA-256 (anche tramite wrapper predefinito)
        let saved = download_and_verify_installer(&format!("http://{addr}/exe"), Some(&valid_hash), &dest).unwrap();
        assert_eq!(saved, dest);
        assert_eq!(std::fs::read(&dest).unwrap(), valid_exe);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apk_solo_dalle_release_che_ce_l_hanno() {
        let exe = json!({ "name": "LookAhead-Setup.exe", "browser_download_url": "https://example.com/LookAhead-Setup.exe" });
        let exe_sha = json!({ "name": "LookAhead-Setup.exe.sha256", "browser_download_url": "https://example.com/exe.sha256" });
        let digest = "c".repeat(64);
        let apk = json!({
            "name": "LookAhead-0.4.0.apk",
            "browser_download_url": "https://example.com/LookAhead-0.4.0.apk",
            "digest": format!("sha256:{digest}")
        });
        let release = |assets: Vec<Value>| json!({ "tag_name": "v0.4.0", "html_url": "https://example.com/r", "body": "", "assets": assets });

        // una release solo per PC non si propone al telefono, al PC sì
        let solo_pc = release(vec![exe.clone(), exe_sha.clone()]);
        assert_eq!(parse_release_for(&solo_pc, "0.3.0", Package::Apk).unwrap(), UpdateCheck::UpToDate { current: "0.3.0".into() });
        assert!(matches!(parse_github_release(&solo_pc, "0.3.0").unwrap(), UpdateCheck::Available(_)));

        // con tutti e due i file ognuno prende il suo, in qualunque ordine
        for assets in [vec![exe.clone(), exe_sha.clone(), apk.clone()], vec![apk.clone(), exe.clone(), exe_sha.clone()]] {
            let doc = release(assets);
            let UpdateCheck::Available(info) = parse_release_for(&doc, "0.3.0", Package::Apk).unwrap() else { panic!("atteso Available") };
            assert_eq!(info.installer_url.as_deref(), Some("https://example.com/LookAhead-0.4.0.apk"));
            assert_eq!(info.sha256.as_deref(), Some(digest.as_str()));
            let UpdateCheck::Available(info) = parse_github_release(&doc, "0.3.0").unwrap() else { panic!("atteso Available") };
            assert_eq!(info.installer_url.as_deref(), Some("https://example.com/LookAhead-Setup.exe"));
            // l'impronta dell'exe non è quella dell'APK
            assert_eq!(find_sha256_asset_url(&doc, Some("LookAhead-0.4.0.apk")), None);
            assert_eq!(find_sha256_asset_url(&doc, Some("LookAhead-Setup.exe")).as_deref(), Some("https://example.com/exe.sha256"));
            assert_eq!(parse_release_for(&doc, "0.4.0", Package::Apk).unwrap(), UpdateCheck::UpToDate { current: "0.4.0".into() });
        }
    }

    #[test]
    fn download_apk_con_avanzamento_e_annullamento() {
        use std::io::Write;
        use std::net::TcpListener;

        let mut apk = b"PK\x03\x04".to_vec();
        apk.resize(300 * 1024, 7);
        let hash = sha256_hex(&apk);
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/app.apk", listener.local_addr().unwrap());
        let served = apk.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.read(&mut [0u8; 2048]);
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", served.len()).as_bytes());
                let _ = stream.write_all(&served);
            }
        });
        let dir = std::env::temp_dir().join(format!("la-sync-apk-{}", uuid::Uuid::now_v7()));
        let dest = dir.join("LookAhead-0.4.0.apk");

        let mut steps = Vec::new();
        let done = download_and_verify_package(Package::Apk, &url, Some(&hash), &dest, Lang::It, &mut |n, total| {
            steps.push((n, total));
            true
        })
        .unwrap();
        assert_eq!(std::fs::read(done).unwrap(), apk);
        assert!(steps.len() > 1 && steps.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(steps.last(), Some(&(apk.len() as u64, Some(apk.len() as u64))));
        std::fs::remove_file(&dest).unwrap();

        // impronta sbagliata, tipo sbagliato e annullato: niente file
        let wrong = "0".repeat(64);
        assert!(download_and_verify_package(Package::Apk, &url, Some(&wrong), &dest, Lang::It, &mut |_, _| true).unwrap_err().contains("SHA-256"));
        assert!(download_and_verify_package(Package::Installer, &url, None, &dest, Lang::En, &mut |_, _| true).unwrap_err().contains("Windows"));
        assert_eq!(download_and_verify_package(Package::Apk, &url, None, &dest, Lang::En, &mut |_, _| false).unwrap_err(), "Download canceled.");
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
