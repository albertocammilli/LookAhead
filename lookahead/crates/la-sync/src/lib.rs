//! Accesso a Supabase e sincronizzazione dei dati locali di Look Ahead.
//!
//! SQLite resta la fonte di verità; questo crate gestisce autenticazione (email + password +
//! codice di conferma a 6 cifre, oppure Google), conservazione sicura dei token nel portachiavi del sistema
//! operativo, e sincronizzazione incrementale tramite `sync_push_v1` / `sync_pull_v1`.

pub mod auth;
pub mod config;
pub mod engine;
pub mod error;
pub mod google;
pub mod rpc;
pub mod token;
pub mod updates;

pub use auth::{SignUpOut, SupabaseClient};
pub use config::{APP_VERSION, SupabaseConfig, version_below};
pub use engine::{
    AccountAction, SyncReport, check_account_match, ensure_fresh_tokens, mark_local_avatar_for_merge, sha256_hex, sync_once,
};
pub use error::SyncError;
pub use google::{EsitoGoogle, GoogleLogin, GooglePkce, leggi_ritorno_url};
pub use rpc::{AvatarMeta, PROFILE_ID, PullResponse, PushResponse};
pub use token::{MemoryTokenStore, OsKeyringStore, SessionTokens, TokenStore};
pub use updates::{
    Package, UpdateCheck, UpdateInfo, check_github_update, check_github_update_for, download_and_verify_installer,
    download_and_verify_installer_lang, download_and_verify_package,
};

#[cfg(test)]
mod tests {
    use la_core::model::Lang;
    use la_store::db::{Db, Record, SyncBatch, SyncRecord};
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::rpc::{build_push_body, parse_pull_response};

    #[test]
    fn controllo_versione_minima() {
        assert!(version_below("0.1.0", "0.2.0"));
        assert!(version_below("0.1.9", "0.1.10"));
        assert!(!version_below("0.1.0", "0.1.0"));
        assert!(!version_below("1.0.0", "0.9.9"));
        assert!(!version_below("0.2.0-beta.1", "0.1.9"));
        assert!(version_below("0.2.0-beta.1", "0.2.0"));
        assert!(!version_below("0.2.0", "0.2.0-beta.1"));
        assert!(version_below("0.1.9", "0.2.0-beta.1"));
    }

    #[test]
    fn errori_http_supabase_tradotti() {
        assert_eq!(
            SyncError::from_http(400, r#"{"error_code":"invalid_credentials","msg":"Invalid login credentials"}"#),
            SyncError::InvalidCredentials
        );
        assert_eq!(
            SyncError::from_http(400, r#"{"error_code":"email_not_confirmed","msg":"Email not confirmed"}"#),
            SyncError::EmailNotConfirmed
        );
        assert_eq!(
            SyncError::from_http(403, r#"{"error_code":"otp_expired","msg":"Token has expired or is invalid"}"#),
            SyncError::InvalidOtp
        );
        assert_eq!(
            SyncError::from_http(401, r#"{"error_code":"otp_expired","msg":"Token has expired or is invalid"}"#),
            SyncError::InvalidOtp
        );
        assert_eq!(SyncError::from_http(429, r#"{"msg":"Email rate limit exceeded"}"#), SyncError::RateLimited);
        assert_eq!(
            SyncError::from_http(400, r#"{"code":400,"error_code":"email_address_invalid","msg":"Email address \"x@y.com\" is invalid"}"#),
            SyncError::InvalidEmail
        );
        assert_eq!(
            SyncError::from_http(400, r#"{"code":400,"error_code":"email_address_not_authorized","msg":"Email address \"x@y.com\" cannot be used as it is not authorized"}"#),
            SyncError::EmailNotAuthorized
        );
        // senza error_code (versioni vecchie di GoTrue) conta il testo
        assert_eq!(SyncError::from_http(422, r#"{"msg":"Unable to validate email address: invalid format"}"#), SyncError::InvalidEmail);
        assert_eq!(SyncError::from_http(401, r#"{"code":"PT401","message":"account_deleted"}"#), SyncError::AccountDeleted);
        assert_eq!(SyncError::from_http(401, r#"{"code":"PT401","message":"unauthorized"}"#), SyncError::Unauthorized);
        assert_eq!(SyncError::from_http(403, r#"{"code":"42501","message":"unauthorized"}"#), SyncError::Unauthorized);

        // Regressioni sulle 4 classificazioni errate di `from_http`
        // 1. `not authorized` generico NON è `EmailNotAuthorized`
        assert_eq!(
            SyncError::from_http(403, r#"{"msg":"User not authorized"}"#),
            SyncError::Server("User not authorized".into())
        );
        assert_eq!(
            SyncError::from_http(400, r#"{"msg":"Email address is not authorized"}"#),
            SyncError::EmailNotAuthorized
        );
        // 2. `already exists` generico NON è `EmailAlreadyRegistered`
        assert_eq!(
            SyncError::from_http(409, r#"{"msg":"The resource already exists"}"#),
            SyncError::Server("The resource already exists".into())
        );
        assert_eq!(
            SyncError::from_http(422, r#"{"error_code":"email_exists","msg":"Email exists"}"#),
            SyncError::EmailAlreadyRegistered
        );
        assert_eq!(
            SyncError::from_http(400, r#"{"msg":"User already exists"}"#),
            SyncError::EmailAlreadyRegistered
        );
        // 3. Refresh token / JWT scaduti sono `Unauthorized`, MAI `InvalidOtp`
        assert_eq!(
            SyncError::from_http(400, r#"{"msg":"Refresh token has expired or is invalid"}"#),
            SyncError::Unauthorized
        );
        assert_eq!(
            SyncError::from_http(401, r#"{"msg":"Token has expired or is invalid"}"#),
            SyncError::Unauthorized
        );
        assert_eq!(
            SyncError::from_http(401, r#"{"msg":"JWT expired"}"#),
            SyncError::Unauthorized
        );
        assert_eq!(
            SyncError::from_http(403, r#"{"msg":"Token has expired or is invalid"}"#),
            SyncError::InvalidOtp
        );
        // 4. `user_not_found` generico NON è `AccountDeleted`
        assert_eq!(
            SyncError::from_http(404, r#"{"error_code":"user_not_found","msg":"User not found"}"#),
            SyncError::Server("User not found".into())
        );
        assert_eq!(
            SyncError::from_http(403, r#"{"msg":"User from sub claim in JWT does not exist"}"#),
            SyncError::AccountDeleted
        );

        assert!(SyncError::AccountDeleted.message(Lang::It).contains("eliminato"));
        assert!(SyncError::AccountDeleted.message(Lang::En).contains("deleted"));
        assert!(SyncError::InvalidEmail.message(Lang::En).contains("email"));
        assert!(SyncError::InvalidOtp.message(Lang::It).contains("Codice"));
        assert!(SyncError::InvalidOtp.message(Lang::En).contains("code"));
    }

    #[test]
    fn email_pulita_e_controllata() {
        use crate::auth::normalize_email;
        assert_eq!(normalize_email("vittorio.cammilli010@gmail.com").unwrap(), "vittorio.cammilli010@gmail.com");
        assert_eq!(normalize_email("  Vittorio.Cammilli010@Gmail.com \n").unwrap(), "vittorio.cammilli010@gmail.com");
        // incollata con caratteri invisibili (spazio a larghezza zero, BOM, spazio non separabile)
        assert_eq!(
            normalize_email("\u{FEFF}vittorio.cammilli010\u{200B}@gmail.com\u{00A0}").unwrap(),
            "vittorio.cammilli010@gmail.com"
        );
        assert_eq!(normalize_email("a@b.it").unwrap(), "a@b.it");
        for sbagliata in ["", "vittorio", "@gmail.com", "a@gmail", "a@@gmail.com", "a@b@c.com", "a@.com", "a@gmail.", "a@gmail..com", "è@gmail.com"] {
            assert_eq!(normalize_email(sbagliata), Err(SyncError::InvalidEmail), "{sbagliata:?}");
        }
    }

    #[test]
    fn mappatura_payload_push_e_pull() {
        let gid = Uuid::now_v7();
        let rid = Uuid::now_v7();
        let batch = SyncBatch {
            sessions: vec![],
            solves: vec![],
            settings: vec![],
            records: vec![
                SyncRecord { kind: "goal".into(), id: gid, data: json!({"aim": "solves"}), updated_at: 100, deleted_at: None },
                SyncRecord { kind: "round".into(), id: rid, data: json!({"event": "333"}), updated_at: 200, deleted_at: None },
                SyncRecord {
                    kind: "profile".into(),
                    id: PROFILE_ID,
                    data: json!({"name": "Ada", "bio": "3x3", "wca": "2019ROSS01", "algs": []}),
                    updated_at: 300,
                    deleted_at: None,
                },
            ],
        };
        let avatar = AvatarMeta { path: "u/avatar.png".into(), hash: "abcd".into(), updated_at: 350 };
        let body = build_push_body(&batch, Some(&avatar));
        let p = &body["p_payload"];
        assert_eq!(p["goals"].as_array().unwrap().len(), 1);
        assert_eq!(p["competitions"].as_array().unwrap().len(), 1);
        assert_eq!(p["profile"]["name"], "Ada");
        assert_eq!(p["profile"]["updated_at"], 300);
        assert_eq!(p["avatar"]["hash"], "abcd");

        // Pull inverso: ricostruisce goal, round, profile e avatar
        let pull_json = json!({
            "server_now": 500,
            "min_app_version": "0.1.0",
            "next_seq": 42,
            "has_more": false,
            "sessions": [],
            "solves": [],
            "settings": [],
            "goals": [{"id": gid, "data": {"aim": "solves"}, "updated_at": 100, "deleted_at": null}],
            "competitions": [{"id": rid, "data": {"event": "333"}, "updated_at": 200, "deleted_at": null}],
            "profile": {
                "name": "Ada",
                "bio": "3x3",
                "wca": "2019ROSS01",
                "main_event": "",
                "main_cube": "",
                "showcase": null,
                "showcase_icons": false,
                "algs": [],
                "updated_at": 300,
                "avatar": {"path": "u/avatar.png", "hash": "abcd", "updated_at": 350}
            }
        });
        let pulled = parse_pull_response(&pull_json).unwrap();
        assert_eq!(pulled.next_seq, 42);
        assert_eq!(pulled.batch.records.len(), 3);
        assert_eq!(pulled.avatar, Some(avatar));
    }

    #[test]
    fn controllo_cambio_account_sicuro() {
        let db = Db::open_in_memory().unwrap();
        let u1 = Uuid::now_v7();
        let u2 = Uuid::now_v7();
        // DB vuoto: installazione nuova
        assert_eq!(check_account_match(&db, u1).unwrap(), AccountAction::FreshInstall);
        // Con dati offline: chiede conferma prima di unire
        db.save_record("goal", &Record { id: Uuid::now_v7(), data: json!({}) }, 100).unwrap();
        assert!(matches!(check_account_match(&db, u1).unwrap(), AccountAction::NeedsMerge { .. }));
        // Collegato a u1: stesso account continua, account diverso con dati chiede come procedere
        db.set_meta("sync_user_id", &u1.to_string()).unwrap();
        assert_eq!(check_account_match(&db, u1).unwrap(), AccountAction::SameAccount);
        assert!(matches!(
            check_account_match(&db, u2).unwrap(),
            AccountAction::DifferentAccount { previous_user_id, .. } if previous_user_id == u1
        ));
    }
}
