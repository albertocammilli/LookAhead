//! Motore di sincronizzazione: invio a blocchi, ricezione dal cursore, avatar e controllo account.

use std::path::Path;
use std::time::UNIX_EPOCH;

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
    /// Esistono dati offline locali non ancora legati a un account: chiedi se unirli o caricare solo l'account.
    NeedsMerge { solves: i64, sessions: i64 },
    /// Il DB locale apparteneva a un altro account e ha dati: chiedi se unirli o caricare solo il nuovo account.
    DifferentAccount { previous_user_id: Uuid, solves: i64, sessions: i64 },
}

/// Controlla come collegare l'account `user_id` al database locale senza perdere mai i dati locali.
pub fn check_account_match(db: &Db, user_id: Uuid) -> Result<AccountAction, SyncError> {
    let prev = db
        .meta("sync_user_id")?
        .and_then(|s| Uuid::parse_str(&s).ok());
    if prev == Some(user_id) {
        return Ok(AccountAction::SameAccount);
    }
    if db.has_user_data()? {
        let counts = db.counts()?;
        return Ok(match prev {
            Some(previous_user_id) => AccountAction::DifferentAccount {
                previous_user_id,
                solves: counts.solves,
                sessions: counts.sessions,
            },
            None => AccountAction::NeedsMerge {
                solves: counts.solves,
                sessions: counts.sessions,
            },
        });
    }
    Ok(AccountAction::FreshInstall)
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

/// Segna l'eventuale avatar già presente su disco da inviare al primo accesso con unione dati,
/// **senza** fabbricare un istante nuovo: se `avatar_updated_at` esiste già resta com'è,
/// altrimenti usa la data di modifica del file su disco (così un'immagine vecchia non sovrascrive
/// mai quella più recente già salvata sul cloud da un altro dispositivo).
pub fn mark_local_avatar_for_merge(db: &Db, data_dir: &Path) -> Result<(), SyncError> {
    let Some((_, _, _, mtime_ms)) = find_local_avatar_info(data_dir) else {
        return Ok(());
    };
    db.set_meta("avatar_dirty", "1")?;
    let existing = db
        .meta("avatar_updated_at")?
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    if existing <= 0 {
        db.set_meta("avatar_updated_at", &mtime_ms.max(1).to_string())?;
    }
    Ok(())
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
    let mut rejected_avatar_upload: Option<String> = None;

    loop {
        let batch = db.dirty_batch(500)?;
        if batch.is_empty() && avatar_to_push.is_none() {
            break;
        }
        ensure_fresh_tokens(client, tokens)?;
        let body = build_push_body(&batch, avatar_to_push.as_ref().map(|a| &a.meta));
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
            let current_local_ts = db
                .meta("avatar_updated_at")?
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            let changed_in_flight = current_local_ts > av.meta.updated_at;
            if !changed_in_flight {
                db.set_meta("avatar_dirty", "0")?;
            }
            if resp.avatar_applied {
                if !changed_in_flight {
                    db.set_meta("avatar_path", &av.meta.path)?;
                    db.set_meta("avatar_hash", &av.meta.hash)?;
                    db.set_meta("avatar_updated_at", &av.meta.updated_at.to_string())?;
                }
                if !av.prev_path.is_empty() && av.prev_path != av.meta.path {
                    let _ = client.delete_avatar(&tokens.access_token, &av.prev_path);
                }
            } else {
                // Il server ha già un avatar più recente (o uguale): non sovrascrivere i metadati
                // locali e rimanda la pulizia del file caricato a dopo il pull, per essere certi
                // che non coincida con il percorso attivo sul server.
                rejected_avatar_upload = av.uploaded_path;
            }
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
        ensure_fresh_tokens(client, tokens)?;
        let body = json!({ "p_since_seq": cursor, "p_limit": 500 });
        let resp_json = client.rpc(&tokens.access_token, "sync_pull_v1", &body)?;
        let resp = parse_pull_response(&resp_json).map_err(SyncError::Server)?;
        if version_below(app_version, &resp.min_app_version) {
            return Err(SyncError::UpdateRequired { min_version: resp.min_app_version });
        }
        report.server_now = resp.server_now;
        if let Some(av) = resp.avatar {
            // Salva subito i metadati in sospeso prima di avanzare `sync_cursor`: se il download
            // o il salvataggio su disco fallisce, il ciclo successivo riprova automaticamente.
            save_pending_avatar(db, &av)?;
            latest_remote_avatar = Some(av);
        }
        let pulled_in_page = resp.batch.len();
        if pulled_in_page > 0 || resp.next_seq > cursor {
            let changed = db.apply_remote(&resp.batch, resp.next_seq)?;
            report.pulled += pulled_in_page;
            if changed > 0 {
                report.reload_needed = true;
            }
            cursor = resp.next_seq;
        }
        if !resp.has_more {
            break;
        }
    }

    // -- 3. Eventuale download/rimozione dell'avatar remoto -------------------------------------
    if latest_remote_avatar.is_none() {
        latest_remote_avatar = load_pending_avatar(db)?;
    }
    if let Some(ref remote_av) = latest_remote_avatar {
        if data_dir.is_some() {
            ensure_fresh_tokens(client, tokens)?;
            let changed = apply_remote_avatar(client, db, data_dir, tokens, remote_av)?;
            clear_pending_avatar(db)?;
            if changed {
                report.avatar_changed = true;
                report.reload_needed = true;
            }
        }
    }

    // Rimuove l'eventuale immagine caricata su Storage ma battuta dal LWW, solo se il percorso non
    // coincide con quello rimasto attivo (per esempio due dispositivi con la stessa foto).
    if let Some(orphan) = rejected_avatar_upload {
        let active_local = db.meta("avatar_path")?.unwrap_or_default();
        let active_remote = latest_remote_avatar.as_ref().map(|a| a.path.as_str()).unwrap_or("");
        if orphan != active_local && orphan != active_remote {
            let _ = client.delete_avatar(&tokens.access_token, &orphan);
        }
    }

    let now_ms = chrono::Utc::now().timestamp_millis();
    db.set_meta("sync_user_id", &tokens.user_id.to_string())?;
    db.set_meta("sync_last_at", &now_ms.to_string())?;
    Ok(report)
}

struct PreparedAvatar {
    meta: AvatarMeta,
    prev_path: String,
    uploaded_path: Option<String>,
}

/// Se `meta.avatar_dirty == "1"`, carica il file `profilo.<ext>` su Supabase Storage con un nome
/// legato all'hash del contenuto (così un avatar più vecchio non può mai sovrascrivere quello più
/// recente di un altro dispositivo prima che `sync_push_v1` decida il LWW) e restituisce i
/// metadati da includere in `sync_push_v1`.
fn prepare_avatar_push(
    client: &SupabaseClient,
    db: &Db,
    data_dir: Option<&Path>,
    tokens: &SessionTokens,
) -> Result<Option<PreparedAvatar>, SyncError> {
    let Some(dir) = data_dir else { return Ok(None) };
    if db.meta("avatar_dirty")?.as_deref() != Some("1") {
        return Ok(None);
    }
    let stored_ts = db
        .meta("avatar_updated_at")?
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|&ts| ts > 0);
    let prev_path = db.meta("avatar_path")?.unwrap_or_default();

    if let Some((ext, mime, bytes, mtime_ms)) = find_local_avatar_info(dir) {
        let updated_at = stored_ts.unwrap_or_else(|| mtime_ms.max(1));
        let hash = sha256_hex(&bytes);
        let path = format!("{}/avatar-{}.{ext}", tokens.user_id, &hash[..16]);
        client.upload_avatar(&tokens.access_token, &path, mime, &bytes)?;
        Ok(Some(PreparedAvatar {
            meta: AvatarMeta { path: path.clone(), hash, updated_at },
            prev_path,
            uploaded_path: Some(path),
        }))
    } else {
        let updated_at = stored_ts.unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
        Ok(Some(PreparedAvatar {
            meta: AvatarMeta {
                path: String::new(),
                hash: String::new(),
                updated_at,
            },
            prev_path,
            uploaded_path: None,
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
    std::fs::create_dir_all(dir).map_err(|e| SyncError::Db(format!("creazione cartella avatar: {e}")))?;
    let tmp = dir.join("profilo.tmp");
    let dst = dir.join(format!("profilo.{ext}"));
    std::fs::write(&tmp, &bytes).map_err(|e| SyncError::Db(format!("scrittura avatar temporaneo: {e}")))?;
    if let Err(e) = std::fs::rename(&tmp, &dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(SyncError::Db(format!("salvataggio avatar: {e}")));
    }
    for (other, _) in AVATAR_EXTS.iter().filter(|(e, _)| *e != ext) {
        let _ = std::fs::remove_file(dir.join(format!("profilo.{other}")));
    }
    db.set_meta("avatar_path", &remote.path)?;
    db.set_meta("avatar_hash", &sha256_hex(&bytes))?;
    db.set_meta("avatar_updated_at", &remote.updated_at.to_string())?;
    db.set_meta("avatar_dirty", "0")?;
    Ok(true)
}

fn save_pending_avatar(db: &Db, av: &AvatarMeta) -> Result<(), SyncError> {
    db.set_meta("avatar_pending_path", &av.path)?;
    db.set_meta("avatar_pending_hash", &av.hash)?;
    db.set_meta("avatar_pending_updated_at", &av.updated_at.to_string())?;
    Ok(())
}

fn load_pending_avatar(db: &Db) -> Result<Option<AvatarMeta>, SyncError> {
    let Some(updated_at) = db
        .meta("avatar_pending_updated_at")?
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|&ts| ts > 0)
    else {
        return Ok(None);
    };
    let path = db.meta("avatar_pending_path")?.unwrap_or_default();
    let hash = db.meta("avatar_pending_hash")?.unwrap_or_default();
    Ok(Some(AvatarMeta { path, hash, updated_at }))
}

fn clear_pending_avatar(db: &Db) -> Result<(), SyncError> {
    db.delete_meta("avatar_pending_path")?;
    db.delete_meta("avatar_pending_hash")?;
    db.delete_meta("avatar_pending_updated_at")?;
    Ok(())
}

fn find_local_avatar(dir: &Path) -> Option<(&'static str, &'static str, Vec<u8>)> {
    find_local_avatar_info(dir).map(|(ext, mime, bytes, _)| (ext, mime, bytes))
}

fn find_local_avatar_info(dir: &Path) -> Option<(&'static str, &'static str, Vec<u8>, i64)> {
    for (ext, mime) in AVATAR_EXTS {
        let p = dir.join(format!("profilo.{ext}"));
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(&p) {
                if bytes.len() <= AVATAR_MAX_BYTES && detect_image_kind(&bytes).is_some() {
                    let mtime_ms = std::fs::metadata(&p)
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(1);
                    return Some((ext, mime, bytes, mtime_ms));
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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::SupabaseConfig;

    fn fake_png(tag: u8) -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&[tag; 24]);
        v
    }

    #[test]
    fn merge_conserva_data_avatar_e_usa_mtime_se_manca() {
        let dir = std::env::temp_dir().join(format!("la-sync-av-merge-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open_in_memory().unwrap();

        // Senza file su disco: non segna nulla
        mark_local_avatar_for_merge(&db, &dir).unwrap();
        assert_eq!(db.meta("avatar_dirty").unwrap(), None);

        // Con file su disco e data già salvata: la data NON cambia
        std::fs::write(dir.join("profilo.png"), fake_png(1)).unwrap();
        db.set_meta("avatar_updated_at", "1234567890").unwrap();
        mark_local_avatar_for_merge(&db, &dir).unwrap();
        assert_eq!(db.meta("avatar_dirty").unwrap().as_deref(), Some("1"));
        assert_eq!(db.meta("avatar_updated_at").unwrap().as_deref(), Some("1234567890"));

        // Senza data in meta: usa la data del file (> 0, non zero)
        db.delete_meta("avatar_updated_at").unwrap();
        db.delete_meta("avatar_dirty").unwrap();
        mark_local_avatar_for_merge(&db, &dir).unwrap();
        assert_eq!(db.meta("avatar_dirty").unwrap().as_deref(), Some("1"));
        let ts: i64 = db.meta("avatar_updated_at").unwrap().unwrap().parse().unwrap();
        assert!(ts > 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    struct MockCloud {
        files: HashMap<String, Vec<u8>>,
        avatar: Option<AvatarMeta>,
        seq: i64,
    }

    fn spawn_mock_cloud(state: Arc<Mutex<MockCloud>>) -> String {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let header_end = loop {
                    let Ok(n) = stream.read(&mut buf) else { break None };
                    if n == 0 {
                        break None;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(pos + 4);
                    }
                };
                let Some(header_end) = header_end else { continue };
                let head = String::from_utf8_lossy(&raw[..header_end]).into_owned();
                let content_len: usize = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length").then(|| v.trim().parse().ok()).flatten()
                    })
                    .unwrap_or(0);
                while raw.len() < header_end + content_len {
                    let Ok(n) = stream.read(&mut buf) else { break };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                }
                let body = &raw[header_end..header_end + content_len.min(raw.len() - header_end)];
                let mut first = head.lines().next().unwrap_or("").split_whitespace();
                let method = first.next().unwrap_or("");
                let target = first.next().unwrap_or("");

                let (status, ctype, resp_body): (&str, &str, Vec<u8>) = if let Some(path) = target.strip_prefix("/storage/v1/object/avatars/") {
                    let mut st = state.lock().unwrap();
                    match method {
                        "POST" => {
                            st.files.insert(path.to_owned(), body.to_vec());
                            ("200 OK", "application/json", b"{}".to_vec())
                        }
                        "GET" => match st.files.get(path) {
                            Some(b) => ("200 OK", "image/png", b.clone()),
                            None => ("404 Not Found", "application/json", b"{}".to_vec()),
                        },
                        "DELETE" => {
                            st.files.remove(path);
                            ("200 OK", "application/json", b"{}".to_vec())
                        }
                        _ => ("405 Method Not Allowed", "text/plain", Vec::new()),
                    }
                } else if target == "/rest/v1/rpc/sync_push_v1" {
                    let req: serde_json::Value = serde_json::from_slice(body).unwrap();
                    let mut st = state.lock().unwrap();
                    let mut av_applied = false;
                    if let Some(av) = req.pointer("/p_payload/avatar").and_then(serde_json::Value::as_object) {
                        let ts = av.get("updated_at").and_then(serde_json::Value::as_i64).unwrap_or(0);
                        let cur_ts = st.avatar.as_ref().map(|a| a.updated_at).unwrap_or(0);
                        if ts > cur_ts {
                            st.seq += 1;
                            st.avatar = Some(AvatarMeta {
                                path: av.get("path").and_then(serde_json::Value::as_str).unwrap_or("").to_owned(),
                                hash: av.get("hash").and_then(serde_json::Value::as_str).unwrap_or("").to_owned(),
                                updated_at: ts,
                            });
                            av_applied = true;
                        }
                    }
                    let resp = json!({
                        "server_now": 5000,
                        "min_app_version": "0.1.0",
                        "applied": { "avatar": av_applied }
                    });
                    ("200 OK", "application/json", resp.to_string().into_bytes())
                } else if target == "/rest/v1/rpc/sync_pull_v1" {
                    let st = state.lock().unwrap();
                    let profile = st.avatar.as_ref().map(|a| {
                        json!({
                            "updated_at": 0,
                            "avatar": { "path": a.path, "hash": a.hash, "updated_at": a.updated_at }
                        })
                    });
                    let resp = json!({
                        "server_now": 5000,
                        "min_app_version": "0.1.0",
                        "next_seq": st.seq,
                        "has_more": false,
                        "sessions": [],
                        "solves": [],
                        "settings": [],
                        "goals": [],
                        "competitions": [],
                        "profile": profile
                    });
                    ("200 OK", "application/json", resp.to_string().into_bytes())
                } else {
                    ("404 Not Found", "text/plain", Vec::new())
                };

                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp_body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&resp_body);
                let _ = stream.flush();
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn avatar_locale_vecchio_non_sovrascrive_quello_piu_recente_sul_cloud() {
        let uid = Uuid::now_v7();
        let mobile_img = fake_png(0xAA);
        let pc_old_img = fake_png(0xBB);
        let mobile_hash = sha256_hex(&mobile_img);
        let mobile_path = format!("{uid}/avatar-{}.png", &mobile_hash[..16]);

        let cloud = Arc::new(Mutex::new(MockCloud {
            files: HashMap::from([(mobile_path.clone(), mobile_img.clone())]),
            avatar: Some(AvatarMeta {
                path: mobile_path.clone(),
                hash: mobile_hash.clone(),
                updated_at: 2_000,
            }),
            seq: 10,
        }));
        let base_url = spawn_mock_cloud(cloud.clone());
        let client = SupabaseClient::new(SupabaseConfig {
            url: base_url,
            anon_key: "test".into(),
            app_version: "0.1.0".into(),
        });

        let dir = std::env::temp_dir().join(format!("la-sync-av-lww-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("profilo.png"), &pc_old_img).unwrap();

        let db = Db::open_in_memory().unwrap();
        // Il PC ha un avatar più vecchio (1000 < 2000) e si unisce all'account
        db.set_meta("avatar_updated_at", "1000").unwrap();
        mark_local_avatar_for_merge(&db, &dir).unwrap();

        let mut tokens = SessionTokens {
            access_token: "tok".into(),
            refresh_token: "ref".into(),
            expires_at: chrono::Utc::now().timestamp() + 3600,
            user_id: uid,
            email: "test@example.com".into(),
        };

        let report = sync_once(&client, &db, Some(&dir), &mut tokens).unwrap();
        assert!(report.avatar_changed);
        assert!(report.reload_needed);
        // Il PC ora ha la foto più recente scaricata dal telefono
        assert_eq!(std::fs::read(dir.join("profilo.png")).unwrap(), mobile_img);
        assert_eq!(db.meta("avatar_dirty").unwrap().as_deref(), Some("0"));
        assert_eq!(db.meta("avatar_updated_at").unwrap().as_deref(), Some("2000"));
        assert_eq!(db.meta("avatar_hash").unwrap().as_deref(), Some(mobile_hash.as_str()));

        // Sul cloud la foto del telefono è intatta e il file orfano del PC è stato ripulito
        let st = cloud.lock().unwrap();
        assert_eq!(st.files.len(), 1);
        assert_eq!(st.files.get(&mobile_path), Some(&mobile_img));
        assert_eq!(st.avatar.as_ref().unwrap().updated_at, 2_000);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn avatar_locale_si_carica_quando_il_cloud_non_ne_ha() {
        let uid = Uuid::now_v7();
        let pc_img = fake_png(0xCC);
        let pc_hash = sha256_hex(&pc_img);
        let expected_path = format!("{uid}/avatar-{}.png", &pc_hash[..16]);

        let cloud = Arc::new(Mutex::new(MockCloud {
            files: HashMap::new(),
            avatar: None,
            seq: 1,
        }));
        let base_url = spawn_mock_cloud(cloud.clone());
        let client = SupabaseClient::new(SupabaseConfig {
            url: base_url,
            anon_key: "test".into(),
            app_version: "0.1.0".into(),
        });

        let dir = std::env::temp_dir().join(format!("la-sync-av-first-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("profilo.png"), &pc_img).unwrap();

        let db = Db::open_in_memory().unwrap();
        db.set_meta("avatar_updated_at", "1500").unwrap();
        mark_local_avatar_for_merge(&db, &dir).unwrap();

        let mut tokens = SessionTokens {
            access_token: "tok".into(),
            refresh_token: "ref".into(),
            expires_at: chrono::Utc::now().timestamp() + 3600,
            user_id: uid,
            email: "test@example.com".into(),
        };

        let report = sync_once(&client, &db, Some(&dir), &mut tokens).unwrap();
        assert!(!report.avatar_changed);
        assert_eq!(db.meta("avatar_dirty").unwrap().as_deref(), Some("0"));
        assert_eq!(db.meta("avatar_path").unwrap().as_deref(), Some(expected_path.as_str()));

        let st = cloud.lock().unwrap();
        assert_eq!(st.files.get(&expected_path), Some(&pc_img));
        assert_eq!(st.avatar.as_ref().unwrap().updated_at, 1500);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn avatar_remoto_riprova_dopo_errore_download_anche_con_cursore_avanzato() {
        let uid = Uuid::now_v7();
        let remote_img = fake_png(0xDD);
        let remote_hash = sha256_hex(&remote_img);
        let remote_path = format!("{uid}/avatar-{}.png", &remote_hash[..16]);

        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let get_attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let get_attempts_srv = get_attempts.clone();
        let remote_path_srv = remote_path.clone();
        let remote_hash_srv = remote_hash.clone();
        let remote_img_srv = remote_img.clone();

        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let header_end = loop {
                    let Ok(n) = stream.read(&mut buf) else { break None };
                    if n == 0 {
                        break None;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(pos + 4);
                    }
                };
                let Some(header_end) = header_end else { continue };
                let head = String::from_utf8_lossy(&raw[..header_end]).into_owned();
                let content_len: usize = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length").then(|| v.trim().parse().ok()).flatten()
                    })
                    .unwrap_or(0);
                while raw.len() < header_end + content_len {
                    let Ok(n) = stream.read(&mut buf) else { break };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                }
                let body = &raw[header_end..header_end + content_len.min(raw.len() - header_end)];
                let target = head.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("");

                let (status, ctype, resp_body): (&str, &str, Vec<u8>) = if target == "/rest/v1/rpc/sync_pull_v1" {
                    let req: serde_json::Value = serde_json::from_slice(body).unwrap();
                    let since = req.get("p_since_seq").and_then(serde_json::Value::as_i64).unwrap_or(0);
                    // Restituisce il profilo con l'avatar solo quando `since < 10`: al secondo sync
                    // (con `sync_cursor == 10`) il pull non rimanda più `profile.avatar`.
                    let profile = if since < 10 {
                        Some(json!({
                            "updated_at": 0,
                            "avatar": {
                                "path": remote_path_srv,
                                "hash": remote_hash_srv,
                                "updated_at": 3_000
                            }
                        }))
                    } else {
                        None
                    };
                    let resp = json!({
                        "server_now": 5000,
                        "min_app_version": "0.1.0",
                        "next_seq": 10,
                        "has_more": false,
                        "sessions": [],
                        "solves": [],
                        "settings": [],
                        "goals": [],
                        "competitions": [],
                        "profile": profile
                    });
                    ("200 OK", "application/json", resp.to_string().into_bytes())
                } else if target == format!("/storage/v1/object/avatars/{remote_path_srv}") {
                    let attempt = get_attempts_srv.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if attempt == 0 {
                        ("500 Internal Server Error", "application/json", br#"{"msg":"temporary error"}"#.to_vec())
                    } else {
                        ("200 OK", "image/png", remote_img_srv.clone())
                    }
                } else {
                    ("404 Not Found", "text/plain", Vec::new())
                };

                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp_body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&resp_body);
                let _ = stream.flush();
            }
        });

        let client = SupabaseClient::new(SupabaseConfig {
            url: format!("http://{addr}"),
            anon_key: "test".into(),
            app_version: "0.1.0".into(),
        });
        let dir = std::env::temp_dir().join(format!("la-sync-av-retry-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open_in_memory().unwrap();
        let mut tokens = SessionTokens {
            access_token: "tok".into(),
            refresh_token: "ref".into(),
            expires_at: chrono::Utc::now().timestamp() + 3600,
            user_id: uid,
            email: "test@example.com".into(),
        };

        // Primo sync: il cursore avanza a 10, ma il download dell'avatar fallisce (HTTP 500)
        let err = sync_once(&client, &db, Some(&dir), &mut tokens).unwrap_err();
        assert!(matches!(err, SyncError::Server(_)));
        assert_eq!(db.meta("sync_cursor").unwrap().as_deref(), Some("10"));
        assert_eq!(db.meta("avatar_pending_updated_at").unwrap().as_deref(), Some("3000"));
        assert_eq!(db.meta("avatar_pending_path").unwrap().as_deref(), Some(remote_path.as_str()));
        assert!(!dir.join("profilo.png").exists());

        // Secondo sync: `sync_pull_v1` non rimanda più l'avatar (`since == 10`), ma il motore riprende
        // dai metadati in sospeso, completa il download e ripulisce `avatar_pending_*`
        let report = sync_once(&client, &db, Some(&dir), &mut tokens).unwrap();
        assert!(report.avatar_changed);
        assert!(report.reload_needed);
        assert_eq!(std::fs::read(dir.join("profilo.png")).unwrap(), remote_img);
        assert_eq!(db.meta("avatar_updated_at").unwrap().as_deref(), Some("3000"));
        assert_eq!(db.meta("avatar_pending_updated_at").unwrap(), None);
        assert_eq!(db.meta("avatar_pending_path").unwrap(), None);
        assert_eq!(db.meta("avatar_pending_hash").unwrap(), None);
        assert_eq!(get_attempts.load(std::sync::atomic::Ordering::SeqCst), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn avatar_push_non_cancella_dirty_se_cambiato_durante_invio() {
        let uid = Uuid::now_v7();
        let img_v1 = fake_png(0x11);
        let img_v2 = fake_png(0x22);

        let dir = std::env::temp_dir().join(format!("la-sync-av-cas-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("profilo.png"), &img_v1).unwrap();
        let db_path = dir.join("test.sqlite");
        let db = Db::open(&db_path).unwrap();
        db.set_meta("avatar_dirty", "1").unwrap();
        db.set_meta("avatar_updated_at", "1000").unwrap();
        db.set_meta("avatar_path", "vecchio/path.png").unwrap();
        db.set_meta("avatar_hash", "vecchiohash").unwrap();

        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let db_path_srv = db_path.clone();
        let dir_srv = dir.clone();
        let img_v2_srv = img_v2.clone();

        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let header_end = loop {
                    let Ok(n) = stream.read(&mut buf) else { break None };
                    if n == 0 {
                        break None;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(pos + 4);
                    }
                };
                let Some(header_end) = header_end else { continue };
                let head = String::from_utf8_lossy(&raw[..header_end]).into_owned();
                let content_len: usize = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length").then(|| v.trim().parse().ok()).flatten()
                    })
                    .unwrap_or(0);
                while raw.len() < header_end + content_len {
                    let Ok(n) = stream.read(&mut buf) else { break };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                }
                let target = head.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("");

                let (status, resp_body) = if target.starts_with("/storage/v1/object/avatars/") {
                    ("200 OK", b"{}".to_vec())
                } else if target == "/rest/v1/rpc/sync_push_v1" {
                    // Simula l'utente che cambia avatar localmente mentre `sync_push_v1` è in corso
                    std::fs::write(dir_srv.join("profilo.png"), &img_v2_srv).unwrap();
                    let db2 = Db::open(&db_path_srv).unwrap();
                    db2.set_meta("avatar_updated_at", "2000").unwrap();
                    db2.set_meta("avatar_dirty", "1").unwrap();
                    let resp = json!({
                        "server_now": 5000,
                        "min_app_version": "0.1.0",
                        "applied": { "avatar": true }
                    });
                    ("200 OK", resp.to_string().into_bytes())
                } else if target == "/rest/v1/rpc/sync_pull_v1" {
                    let resp = json!({
                        "server_now": 5000,
                        "min_app_version": "0.1.0",
                        "next_seq": 1,
                        "has_more": false,
                        "sessions": [],
                        "solves": [],
                        "settings": [],
                        "goals": [],
                        "competitions": [],
                        "profile": null
                    });
                    ("200 OK", resp.to_string().into_bytes())
                } else {
                    ("404 Not Found", Vec::new())
                };

                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp_body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&resp_body);
                let _ = stream.flush();
            }
        });

        let client = SupabaseClient::new(SupabaseConfig {
            url: format!("http://{addr}"),
            anon_key: "test".into(),
            app_version: "0.1.0".into(),
        });
        let mut tokens = SessionTokens {
            access_token: "tok".into(),
            refresh_token: "ref".into(),
            expires_at: chrono::Utc::now().timestamp() + 3600,
            user_id: uid,
            email: "test@example.com".into(),
        };

        sync_once(&client, &db, Some(&dir), &mut tokens).unwrap();
        // Il nuovo avatar locale (ts=2000) NON deve perdere `avatar_dirty` né essere sovrascritto
        // dai metadati stantii del push v1 (ts=1000)
        assert_eq!(db.meta("avatar_dirty").unwrap().as_deref(), Some("1"));
        assert_eq!(db.meta("avatar_updated_at").unwrap().as_deref(), Some("2000"));
        assert_eq!(db.meta("avatar_path").unwrap().as_deref(), Some("vecchio/path.png"));
        assert_eq!(db.meta("avatar_hash").unwrap().as_deref(), Some("vecchiohash"));

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_token_nel_mezzo_del_ciclo_pull_multipagina() {
        let uid = Uuid::now_v7();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let seen_auths = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_auths_srv = seen_auths.clone();

        std::thread::spawn(move || {
            let mut refresh_count = 0usize;
            let mut pull_count = 0usize;
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let header_end = loop {
                    let Ok(n) = stream.read(&mut buf) else { break None };
                    if n == 0 {
                        break None;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(pos + 4);
                    }
                };
                let Some(header_end) = header_end else { continue };
                let head = String::from_utf8_lossy(&raw[..header_end]).into_owned();
                let content_len: usize = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length").then(|| v.trim().parse().ok()).flatten()
                    })
                    .unwrap_or(0);
                while raw.len() < header_end + content_len {
                    let Ok(n) = stream.read(&mut buf) else { break };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                }
                let target = head.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("");
                let auth_hdr = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("authorization").then(|| v.trim().to_owned())
                    })
                    .unwrap_or_default();

                let (status, resp_body) = if target == "/auth/v1/token?grant_type=refresh_token" {
                    refresh_count += 1;
                    // I primi due refresh restituiscono token che scadono tra 10s (dentro la
                    // finestra di 60s): così il pull pagina 1 usa `tok-v2` e il pull pagina 2
                    // deve rinnovare ancora nel mezzo del ciclo passando a `tok-v3`.
                    let exp = if refresh_count < 3 {
                        chrono::Utc::now().timestamp() + 10
                    } else {
                        chrono::Utc::now().timestamp() + 3600
                    };
                    let resp = json!({
                        "access_token": format!("tok-v{refresh_count}"),
                        "refresh_token": format!("ref-v{refresh_count}"),
                        "expires_at": exp,
                        "user": { "id": uid, "email": "test@example.com" }
                    });
                    ("200 OK", resp.to_string().into_bytes())
                } else if target == "/rest/v1/rpc/sync_pull_v1" {
                    seen_auths_srv.lock().unwrap().push(auth_hdr);
                    pull_count += 1;
                    let has_more = pull_count == 1;
                    let resp = json!({
                        "server_now": 5000,
                        "min_app_version": "0.1.0",
                        "next_seq": pull_count as i64,
                        "has_more": has_more,
                        "sessions": [],
                        "solves": [],
                        "settings": [],
                        "goals": [],
                        "competitions": [],
                        "profile": null
                    });
                    ("200 OK", resp.to_string().into_bytes())
                } else {
                    ("404 Not Found", Vec::new())
                };

                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp_body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&resp_body);
                let _ = stream.flush();
            }
        });

        let client = SupabaseClient::new(SupabaseConfig {
            url: format!("http://{addr}"),
            anon_key: "test".into(),
            app_version: "0.1.0".into(),
        });
        let db = Db::open_in_memory().unwrap();
        let mut tokens = SessionTokens {
            access_token: "tok-v0".into(),
            refresh_token: "ref-v0".into(),
            // Scaduto: forza il refresh iniziale, poi il server restituisce un token vicino alla
            // scadenza così il pull deve rinnovare ancora prima della pagina 2.
            expires_at: chrono::Utc::now().timestamp() - 5,
            user_id: uid,
            email: "test@example.com".into(),
        };

        sync_once(&client, &db, None, &mut tokens).unwrap();
        let auths = seen_auths.lock().unwrap();
        assert_eq!(auths.len(), 2);
        assert_ne!(auths[0], auths[1], "il secondo pull deve usare il token rinnovato nel mezzo del ciclo");
        assert_eq!(auths[1], format!("Bearer {}", tokens.access_token));
    }
}
