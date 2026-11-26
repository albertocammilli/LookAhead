//! Controllo e download degli aggiornamenti da GitHub Releases.
//!
//! Interroga `GET /repos/<owner>/<repo>/releases/latest` sul repository pubblico di Look Ahead,
//! confronta il tag con la versione installata e, se disponibile, scarica `LookAhead-Setup.exe`
//! verificandone l'impronta SHA-256 prima di avviarlo.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;

use crate::config::version_below;
use crate::engine::sha256_hex;

/// Repository GitHub pubblico predefinito (sovrascrivibile con `LOOKAHEAD_UPDATE_REPO`).
pub const DEFAULT_GITHUB_REPO: &str = "albertocammilli/cstimerpro";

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

/// Controlla l'ultima release pubblicata su GitHub rispetto a `current_version`.
pub fn check_github_update(current_version: &str) -> Result<UpdateCheck, String> {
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
    let mut check = parse_github_release(&doc, current_version)?;

    // Se l'asset non espone `digest`, prova a leggere l'eventuale file `.sha256` allegato alla release
    if let UpdateCheck::Available(ref mut info) = check {
        if info.sha256.is_none() {
            if let Some(sha_url) = find_sha256_asset_url(&doc) {
                if let Ok(mut r) = agent
                    .get(&sha_url)
                    .header("User-Agent", &format!("LookAhead/{current_version}"))
                    .call()
                {
                    if (200..300).contains(&r.status().as_u16()) {
                        if let Ok(text) = r.body_mut().with_config().limit(4096).read_to_string() {
                            info.sha256 = parse_sha256_text(&text);
                        }
                    }
                }
            }
        }
    }
    Ok(check)
}

/// Decodifica la risposta JSON di GitHub `/releases/latest`.
pub fn parse_github_release(doc: &Value, current_version: &str) -> Result<UpdateCheck, String> {
    let tag = doc
        .get("tag_name")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_start_matches('v').to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "tag_name mancante".to_owned())?;

    if !version_below(current_version, &tag) {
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

    let mut installer_url = None;
    let mut sha256 = None;
    if let Some(assets) = doc.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let name = asset.get("name").and_then(Value::as_str).unwrap_or_default();
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".exe") && (lower.contains("setup") || installer_url.is_none()) {
                installer_url = asset
                    .get("browser_download_url")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                sha256 = asset
                    .get("digest")
                    .and_then(Value::as_str)
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .and_then(parse_sha256_text);
                if lower.contains("setup") {
                    break;
                }
            }
        }
    }

    Ok(UpdateCheck::Available(UpdateInfo {
        version: tag,
        notes,
        page_url,
        installer_url,
        sha256,
    }))
}

fn find_sha256_asset_url(doc: &Value) -> Option<String> {
    let assets = doc.get("assets")?.as_array()?;
    for asset in assets {
        let name = asset.get("name").and_then(Value::as_str).unwrap_or_default().to_ascii_lowercase();
        if name.ends_with(".sha256") || name == "checksums.txt" {
            return asset.get("browser_download_url").and_then(Value::as_str).map(str::to_owned);
        }
    }
    None
}

fn parse_sha256_text(text: &str) -> Option<String> {
    let token = text.split_whitespace().next()?.trim().to_ascii_lowercase();
    (token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())).then_some(token)
}

/// Scarica l'installer in `dest` (passando da `.tmp`) e, se `expected_sha256` è presente,
/// controlla che l'impronta SHA-256 coincida prima di restituire il percorso finale.
pub fn download_and_verify_installer(
    url: &str,
    expected_sha256: Option<&str>,
    dest: &Path,
) -> Result<PathBuf, String> {
    let agent = http_agent(180);
    let mut resp = agent
        .get(url)
        .header("User-Agent", "LookAhead-Updater")
        .call()
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Download fallito (HTTP {status})"));
    }
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    if bytes.len() < 1024 || !bytes.starts_with(b"MZ") {
        return Err("Il file scaricato non è un eseguibile Windows valido.".to_owned());
    }
    if let Some(expected) = expected_sha256 {
        let actual = sha256_hex(&bytes);
        if !actual.eq_ignore_ascii_case(expected) {
            return Err("Controllo integrità SHA-256 non riuscito: file non valido.".to_owned());
        }
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dest.with_extension("exe.tmp");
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
            "html_url": "https://github.com/albertocammilli/cstimerpro/releases/tag/v0.2.0",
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
}
