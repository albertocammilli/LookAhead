//! Traduzione tra `la_store::db::SyncBatch` e il contratto JSON di `sync_push_v1` / `sync_pull_v1`.

use la_store::db::{SyncBatch, SyncRecord, SyncSession, SyncSetting, SyncSolve};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

/// Identificativo fisso del documento `profile` locale ("LookAheadProfilo", lo stesso di `personal.rs`).
pub const PROFILE_ID: Uuid = Uuid::from_u128(0x4c6f_6f6b_4168_6561_6450_726f_6669_6c6f);

/// Metadati dell'immagine del profilo scambiati nel payload di sincronizzazione.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarMeta {
    pub path: String,
    pub hash: String,
    pub updated_at: i64,
}

/// Risposta decodificata di `sync_push_v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushResponse {
    pub server_now: i64,
    pub min_app_version: String,
    /// Vero se i metadati dell'avatar inclusi in questo push hanno vinto il LWW lato server.
    pub avatar_applied: bool,
}

/// Risposta decodificata di `sync_pull_v1`.
#[derive(Clone, Debug, PartialEq)]
pub struct PullResponse {
    pub server_now: i64,
    pub min_app_version: String,
    pub next_seq: i64,
    pub has_more: bool,
    pub batch: SyncBatch,
    pub avatar: Option<AvatarMeta>,
}

/// Costruisce il parametro `{ "p_payload": ... }` per `sync_push_v1`.
pub fn build_push_body(batch: &SyncBatch, avatar: Option<&AvatarMeta>) -> Value {
    let mut goals = Vec::new();
    let mut competitions = Vec::new();
    let mut profile = Value::Null;

    for r in &batch.records {
        match r.kind.as_str() {
            "goal" => goals.push(json!({
                "id": r.id,
                "data": r.data,
                "updated_at": r.updated_at,
                "deleted_at": r.deleted_at,
            })),
            "round" => competitions.push(json!({
                "id": r.id,
                "data": r.data,
                "updated_at": r.updated_at,
                "deleted_at": r.deleted_at,
            })),
            "profile" if r.id == PROFILE_ID && r.deleted_at.is_none() => {
                let mut obj = r.data.as_object().cloned().unwrap_or_default();
                obj.insert("updated_at".to_owned(), Value::from(r.updated_at));
                profile = Value::Object(obj);
            }
            _ => {}
        }
    }

    let avatar_val = match avatar {
        Some(a) => json!({ "path": a.path, "hash": a.hash, "updated_at": a.updated_at }),
        None => Value::Null,
    };

    json!({
        "p_payload": {
            "sessions": batch.sessions,
            "solves": batch.solves,
            "settings": batch.settings,
            "goals": goals,
            "competitions": competitions,
            "profile": profile,
            "avatar": avatar_val,
        }
    })
}

/// Decodifica la risposta di `sync_push_v1`.
pub fn parse_push_response(val: &Value) -> PushResponse {
    PushResponse {
        server_now: val.get("server_now").and_then(Value::as_i64).unwrap_or(0),
        min_app_version: val.get("min_app_version").and_then(Value::as_str).unwrap_or("0.1.0").to_owned(),
        avatar_applied: val.pointer("/applied/avatar").and_then(Value::as_bool).unwrap_or(false),
    }
}

/// Decodifica la risposta di `sync_pull_v1` in un `SyncBatch` locale + eventuale `AvatarMeta`.
pub fn parse_pull_response(val: &Value) -> Result<PullResponse, String> {
    let sessions: Vec<SyncSession> = val
        .get("sessions")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| format!("sessions: {e}"))?
        .unwrap_or_default();
    let solves: Vec<SyncSolve> = val
        .get("solves")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| format!("solves: {e}"))?
        .unwrap_or_default();
    let settings: Vec<SyncSetting> = val
        .get("settings")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| format!("settings: {e}"))?
        .unwrap_or_default();

    let mut records = Vec::new();
    for (field, kind) in [("goals", "goal"), ("competitions", "round")] {
        if let Some(items) = val.get(field).and_then(Value::as_array) {
            for item in items {
                let Some(id) = item.get("id").and_then(Value::as_str).and_then(|s| Uuid::parse_str(s).ok()) else {
                    continue;
                };
                records.push(SyncRecord {
                    kind: kind.to_owned(),
                    id,
                    data: item.get("data").cloned().unwrap_or_else(|| json!({})),
                    updated_at: item.get("updated_at").and_then(Value::as_i64).unwrap_or(0),
                    deleted_at: item.get("deleted_at").and_then(Value::as_i64),
                });
            }
        }
    }

    let mut avatar = None;
    if let Some(prof) = val.get("profile").and_then(Value::as_object) {
        let updated_at = prof.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
        if updated_at > 0 {
            let mut doc = serde_json::Map::new();
            for key in ["name", "bio", "wca", "main_event", "main_cube", "showcase", "showcase_icons", "algs"] {
                if let Some(v) = prof.get(key) {
                    doc.insert(key.to_owned(), v.clone());
                }
            }
            records.push(SyncRecord {
                kind: "profile".to_owned(),
                id: PROFILE_ID,
                data: Value::Object(doc),
                updated_at,
                deleted_at: None,
            });
        }
        if let Some(av) = prof.get("avatar").and_then(Value::as_object) {
            let av_ts = av.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
            if av_ts > 0 {
                avatar = Some(AvatarMeta {
                    path: av.get("path").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    hash: av.get("hash").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    updated_at: av_ts,
                });
            }
        }
    }

    Ok(PullResponse {
        server_now: val.get("server_now").and_then(Value::as_i64).unwrap_or(0),
        min_app_version: val.get("min_app_version").and_then(Value::as_str).unwrap_or("0.1.0").to_owned(),
        next_seq: val.get("next_seq").and_then(Value::as_i64).unwrap_or(0),
        has_more: val.get("has_more").and_then(Value::as_bool).unwrap_or(false),
        batch: SyncBatch { sessions, solves, settings, records },
        avatar,
    })
}
