//! Motore di sincronizzazione: invio a blocchi, ricezione dal cursore, avatar e controllo account.

use std::path::Path;

use la_store::db::Db;
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::SupabaseClient;
use crate::config::version_below;
use crate::error::SyncError;
use crate::rpc::{AvatarMeta, build_push_body, parse_pull_response, parse_push_response};
use crate::token::SessionTokens;

/// Limite massimo dell'avatar (2 MB, come `la_app::core::images::PROFILE_MAX`).
const AVATAR_MAX_BYTES: usize = 2 * 1024 * 1024;
const AVATAR_EXTS: [(&str, &str); 5] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    ("bmp", "image/bmp"),
];

/// Risultato di un ciclo completo di sincronizzazione (push + pull).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub pushed: usize,
    pub pulled: usize,
    /// Vero se `apply_remote` ha modificato almeno una riga nel DB locale (serve ricaricare `Core`).
    pub reload_needed: bool,
    /// Vero se l'immagine del profilo su disco è cambiata.
    pub avatar_changed: bool,
    pub server_now: i64,
}

/// Cosa fare prima di associare il DB locale all'account `user_id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountAction {
    /// Installazione nuova senza dati utente: scarica direttamente dal cloud.
    FreshInstall,
    /// Stesso account già collegato a questo DB: continua dal cursore salvato.
    SameAccount,
    /// Esistono dati offline locali non ancora legati a un account: chiedi conferma per unirli.
    NeedsMerge { solves: i64, sessions: i64 },
    /// Il DB locale apparteneva a un altro account: chiedi conferma per sostituire (con copia di sicurezza).
    DifferentAccount { previous_user_id: Uuid },
}

/// Controlla come collegare l'account `user_id` al database locale senza mai mescolare due account.
pub fn check_account_match(db: &Db, user_id: Uuid) -> Result<AccountAction, SyncError> {
    if let Some(prev_str) = db.meta("sync_user_id")? {
        if let Ok(prev_id) = Uuid::parse_str(&prev_str) {
            return Ok(if prev_id == user_id {
                AccountAction::SameAccount
            } else {
                AccountAction::DifferentAccount { previous_user_id: prev_id }
            });
        }
    }
    if db.has_user_data()? {
        let counts = db.counts()?;
        Ok(AccountAction::NeedsMerge {
            solves: counts.solves,
            sessions: counts.sessions,
        })
    } else {
        Ok(AccountAction::FreshInstall)
    }
}

/// Hash SHA-256 esadecimale (minuscolo) di un'immagine avatar.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Rinnova i token se scadono entro 60 secondi. Restituisce `true` se sono stati rinnovati.
pub fn ensure_fresh_tokens(client: &SupabaseClient, tokens: &mut SessionTokens) -> Result<bool, SyncError> {
    let now_secs = chrono::Utc::now().timestamp();
    if !tokens.is_expiring(now_secs, 60) {
        return Ok(false);
    }
    let refreshed = client.refresh(&tokens.refresh_token, &tokens.email)?;
    *tokens = refreshed;
    Ok(true)
}

/// Esegue un ciclo completo di sincronizzazione (push a blocchi + pull dal cursore + avatar).
pub fn sync_once(
    client: &SupabaseClient,
    db: &Db,
    data_dir: Option<&Path>,
    tokens: &mut SessionTokens,
) -> Result<SyncReport, SyncError> {
    ensure_fresh_tokens(client, tokens)?;

    let mut report = SyncReport::default();
    let app_version = &client.config().app_version;

    // -- 1. Push a blocchi di righe dirty + eventuale avatar ------------------------------------
    let mut avatar_to_push = prepare_avatar_push(client, db, data_dir, tokens)?;

    loop {
        let batch = db.dirty_batch(500)?;
        if batch.is_empty() && avatar_to_push.is_none() {
            break;
        }
        let body = build_push_body(&batch, avatar_to_push.as_ref());
        let resp_json = client.rpc(&tokens.access_token, "sync_push_v1", &body)?;
        let resp = parse_push_response(&resp_json);
        if version_below(app_version, &resp.min_app_version) {
            return Err(SyncError::UpdateRequired { min_version: resp.min_app_version });
        }
        report.server_now = resp.server_now;
        if !batch.is_empty() {
            db.clear_dirty(&batch)?;
            report.pushed += batch.len();
        }
        if let Some(av) = avatar_to_push.take() {
            db.set_meta("avatar_dirty", "0")?;
            db.set_meta("avatar_path", &av.path)?;
            db.set_meta("avatar_hash", &av.hash)?;
            db.set_meta("avatar_updated_at", &av.updated_at.to_string())?;
        }
        if batch.len() < 500 {
            break;
        }
    }

    // -- 2. Pull a pagine dal cursore lato server -----------------------------------------------
    let mut cursor: i64 = db
        .meta("sync_cursor")?
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let mut latest_remote_avatar: Option<AvatarMeta> = None;

    loop {
        let body = json!({ "p_since_seq": cursor, "p_limit": 500 });
        let resp_json = client.rpc(&tokens.access_token, "sync_pull_v1", &body)?;
        let resp = parse_pull_response(&resp_json).map_err(SyncError::Server)?;
        if version_below(app_version, &resp.min_app_version) {
            return Err(SyncError::UpdateRequired { min_version: resp.min_app_version });
        }
        report.server_now = resp.server_now;
        let pulled_in_page = resp.batch.len();
        if pulled_in_page > 0 || resp.next_seq > cursor {
            let changed = db.apply_remote(&resp.batch, resp.next_seq)?;
            report.pulled += pulled_in_page;
            if changed > 0 {
                report.reload_needed = true;
            }
            cursor = resp.next_seq;
        }
        if let Some(av) = resp.avatar {
            latest_remote_avatar = Some(av);
        }
        if !resp.has_more {
            break;
        }
    }

    // -- 3. Eventuale download/rimozione dell'avatar remoto -------------------------------------
    if let Some(remote_av) = latest_remote_avatar {
        if apply_remote_avatar(client, db, data_dir, tokens, &remote_av)? {
            report.avatar_changed = true;
            report.reload_needed = true;
        }
    }

    let now_ms = chrono::Utc::now().timestamp_millis();
    db.set_meta("sync_user_id", &tokens.user_id.to_string())?;
    db.set_meta("sync_last_at", &now_ms.to_string())?;
    Ok(report)
}

/// Se `meta.avatar_dirty == "1"`, carica (o rimuove) il file `profilo.<ext>` su Supabase Storage
/// e restituisce i metadati da includere in `sync_push_v1`.
fn prepare_avatar_push(
    client: &SupabaseClient,
    db: &Db,
    data_dir: Option<&Path>,
    tokens: &SessionTokens,
) -> Result<Option<AvatarMeta>, SyncError> {
    let Some(dir) = data_dir else { return Ok(None) };
    if db.meta("avatar_dirty")?.as_deref() != Some("1") {
        return Ok(None);
    }
    let updated_at = db
        .meta("avatar_updated_at")?
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    let prev_path = db.meta("avatar_path")?.unwrap_or_default();

    if let Some((ext, mime, bytes)) = find_local_avatar(dir) {
        let hash = sha256_hex(&bytes);
        let path = format!("{}/avatar.{ext}", tokens.user_id);
        client.upload_avatar(&tokens.access_token, &path, mime, &bytes)?;
        if !prev_path.is_empty() && prev_path != path {
            let _ = client.delete_avatar(&tokens.access_token, &prev_path);
        }
        Ok(Some(AvatarMeta { path, hash, updated_at }))
    } else {
        if !prev_path.is_empty() {
            let _ = client.delete_avatar(&tokens.access_token, &prev_path);
        }
        Ok(Some(AvatarMeta {
            path: String::new(),
            hash: String::new(),
            updated_at,
        }))
    }
}

/// Applica i metadati dell'avatar ricevuti dal server se più recenti di quello locale.
fn apply_remote_avatar(
    client: &SupabaseClient,
    db: &Db,
    data_dir: Option<&Path>,
    tokens: &SessionTokens,
    remote: &AvatarMeta,
) -> Result<bool, SyncError> {
    let Some(dir) = data_dir else { return Ok(false) };
    let local_ts = db
        .meta("avatar_updated_at")?
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let local_hash = db.meta("avatar_hash")?.unwrap_or_default();
    if remote.updated_at <= local_ts {
        return Ok(false);
    }
    if remote.path.is_empty() {
        remove_local_avatars(dir);
        db.set_meta("avatar_path", "")?;
        db.set_meta("avatar_hash", "")?;
        db.set_meta("avatar_updated_at", &remote.updated_at.to_string())?;
        db.set_meta("avatar_dirty", "0")?;
        return Ok(!local_hash.is_empty());
    }
    if remote.hash == local_hash && find_local_avatar(dir).is_some() {
        db.set_meta("avatar_updated_at", &remote.updated_at.to_string())?;
        return Ok(false);
    }
    let Some(bytes) = client.download_avatar(&tokens.access_token, &remote.path)? else {
        return Ok(false);
    };
    if bytes.len() > AVATAR_MAX_BYTES {
        return Ok(false);
    }
    let Some((ext, _)) = detect_image_kind(&bytes) else {
        return Ok(false);
    };
    let _ = std::fs::create_dir_all(dir);
    let tmp = dir.join("profilo.tmp");
    let dst = dir.join(format!("profilo.{ext}"));
    if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &dst).is_ok() {
        for (other, _) in AVATAR_EXTS.iter().filter(|(e, _)| *e != ext) {
            let _ = std::fs::remove_file(dir.join(format!("profilo.{other}")));
        }
        db.set_meta("avatar_path", &remote.path)?;
        db.set_meta("avatar_hash", &sha256_hex(&bytes))?;
        db.set_meta("avatar_updated_at", &remote.updated_at.to_string())?;
        db.set_meta("avatar_dirty", "0")?;
        return Ok(true);
    }
    Ok(false)
}

fn find_local_avatar(dir: &Path) -> Option<(&'static str, &'static str, Vec<u8>)> {
    for (ext, mime) in AVATAR_EXTS {
        let p = dir.join(format!("profilo.{ext}"));
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(&p) {
                if bytes.len() <= AVATAR_MAX_BYTES && detect_image_kind(&bytes).is_some() {
                    return Some((ext, mime, bytes));
                }
            }
        }
    }
    None
}

fn remove_local_avatars(dir: &Path) {
    for (ext, _) in AVATAR_EXTS {
        let p = dir.join(format!("profilo.{ext}"));
        if p.is_file() {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn detect_image_kind(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    let found = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "gif"
    } else if bytes.len() >= 14 && bytes.starts_with(b"BM") {
        "bmp"
    } else {
        return None;
    };
    AVATAR_EXTS.iter().copied().find(|(e, _)| *e == found)
}
