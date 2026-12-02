//! Database locale (SQLite): la fonte di verità dell'app.
//!
//! Ogni riga ha un UUID generato sul dispositivo, `updated_at` e `deleted_at`: un'eliminazione
//! lascia un segnaposto, così un altro dispositivo potrà sapere che la riga non c'è più
//! (sincronizzazione, fase 4). Le scritture sono piccole: una solve nuova è una riga, non la
//! sessione intera.
//!
//! Tabelle:
//! - `sessions`, `solves`: l'elenco delle sessioni e le loro solve. L'ordine delle solve è la
//!   colonna `ord` (crescente con l'inserimento): una solve eliminata e ripristinata con
//!   "annulla" torna al suo posto.
//! - `settings`: una riga per chiave, valore in JSON.
//! - `records`: documenti JSON con un tipo (`goal`, `competition`...) e un identificativo.
//! - `meta`: valori del dispositivo (sessione aperta, versione dei dati importati).
//!
//! Lo schema cambia solo con migrazioni numerate ([`MIGRATIONS`]); prima di migrare un file
//! che esiste già se ne fa una copia accanto (`.v<versione>.bak`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use la_core::model::{Input, Lang, Session, SessionId, SessionKind, Sessions, Solve, Training};
use la_core::settings::Settings;
use la_core::value::Penalty;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// Ogni voce porta lo schema dalla versione del suo indice alla successiva. Si aggiunge in
/// fondo, non si modifica mai una migrazione già rilasciata.
const MIGRATIONS: [&str; 4] = [
    "
    CREATE TABLE meta (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    ) WITHOUT ROWID;
    CREATE TABLE sessions (
        id BLOB PRIMARY KEY,
        name TEXT NOT NULL,
        event TEXT NOT NULL,
        kind TEXT NOT NULL,
        training_set TEXT NOT NULL DEFAULT '',
        training_cases TEXT NOT NULL DEFAULT '[]',
        position INTEGER NOT NULL,
        created INTEGER NOT NULL,
        used INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER
    ) WITHOUT ROWID;
    CREATE TABLE solves (
        id BLOB PRIMARY KEY,
        session_id BLOB NOT NULL REFERENCES sessions(id),
        ord INTEGER NOT NULL,
        raw INTEGER NOT NULL,
        penalty INTEGER NOT NULL,
        scramble TEXT NOT NULL DEFAULT '',
        date INTEGER NOT NULL,
        comment TEXT NOT NULL DEFAULT '',
        case_id TEXT NOT NULL DEFAULT '',
        recon TEXT NOT NULL DEFAULT '',
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER
    ) WITHOUT ROWID;
    CREATE INDEX solves_by_session ON solves (session_id, ord);
    CREATE INDEX solves_by_change ON solves (updated_at);
    CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL,
        updated_at INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE TABLE records (
        kind TEXT NOT NULL,
        id BLOB NOT NULL,
        data TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        deleted_at INTEGER,
        PRIMARY KEY (kind, id)
    ) WITHOUT ROWID;
    ",
    "
    ALTER TABLE sessions ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE solves   ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE settings ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE records  ADD COLUMN dirty INTEGER NOT NULL DEFAULT 1;
    CREATE INDEX sessions_dirty ON sessions (updated_at) WHERE dirty = 1;
    CREATE INDEX solves_dirty   ON solves   (updated_at) WHERE dirty = 1;
    CREATE INDEX settings_dirty ON settings (updated_at) WHERE dirty = 1;
    CREATE INDEX records_dirty  ON records  (updated_at) WHERE dirty = 1;
    ",
    // Come è stata cronometrata la solve (`Input`): vuoto = sconosciuto. Il cloud non la
    // conosce ancora: va e torna senza toccare il valore locale (vedi `apply_remote`).
    "
    ALTER TABLE solves ADD COLUMN input TEXT NOT NULL DEFAULT '';
    ",
    // Vero (1) se la sessione è stata creata sull'app mobile.
    "
    ALTER TABLE sessions ADD COLUMN mobile INTEGER NOT NULL DEFAULT 0;
    UPDATE sessions SET mobile = 1 WHERE kind = 'normal' AND (name = 'mobile' OR name LIKE '% mobile');
    ",
];

/// Distanza tra i numeri d'ordine di due solve aggiunte una dopo l'altra.
const ORD_STEP: i64 = 1024;

#[derive(Debug)]
pub enum DbError {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    /// Il file è di una versione dell'app più nuova di questa.
    Newer { found: i64, known: i64 },
    /// Una riga non si legge (tipo di sessione sconosciuto, identificativo rovinato...).
    Corrupt(String),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::Sqlite(e) => write!(f, "database: {e}"),
            DbError::Io(e) => write!(f, "file del database: {e}"),
            DbError::Newer { found, known } => {
                write!(f, "il database è della versione {found}, questa app conosce fino alla {known}: aggiorna l'app")
            }
            DbError::Corrupt(what) => write!(f, "dati rovinati: {what}"),
        }
    }
}

impl std::error::Error for DbError {}

impl From<rusqlite::Error> for DbError {
    fn from(e: rusqlite::Error) -> Self {
        DbError::Sqlite(e)
    }
}

impl From<std::io::Error> for DbError {
    fn from(e: std::io::Error) -> Self {
        DbError::Io(e)
    }
}

pub type DbResult<T> = Result<T, DbError>;

fn uuid_of(bytes: Vec<u8>) -> DbResult<Uuid> {
    Uuid::from_slice(&bytes).map_err(|_| DbError::Corrupt("identificativo".to_owned()))
}

/// Un documento JSON con il suo identificativo (obiettivo, gara...).
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: Uuid,
    pub data: Value,
}

pub struct Db {
    conn: Connection,
}

impl Db {
    /// Apre (o crea) il database e lo porta all'ultima versione dello schema.
    pub fn open(path: &Path) -> DbResult<Db> {
        let existed = path.exists();
        let conn = Connection::open(path)?;
        let db = Db { conn };
        db.setup()?;
        let version = db.schema_version()?;
        if existed && version > 0 && (version as usize) < MIGRATIONS.len() {
            // copia di sicurezza prima di cambiare lo schema di un file che esiste già
            db.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            std::fs::copy(path, backup_path(path, version))?;
        }
        db.migrate()?;
        Ok(db)
    }

    /// Database in memoria, per i test.
    pub fn open_in_memory() -> DbResult<Db> {
        let db = Db { conn: Connection::open_in_memory()? };
        db.setup()?;
        db.migrate()?;
        Ok(db)
    }

    fn setup(&self) -> DbResult<()> {
        // WAL: le letture non aspettano le scritture; NORMAL: una solve si scrive in meno di un
        // millisecondo e resta al sicuro da una chiusura improvvisa dell'app; busy_timeout evita
        // errori SQLITE_BUSY quando il thread di sincronizzazione accede al database in parallelo.
        self.conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
        Ok(())
    }

    pub fn schema_version(&self) -> DbResult<i64> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    fn migrate(&self) -> DbResult<()> {
        let known = MIGRATIONS.len() as i64;
        let found = self.schema_version()?;
        if found > known {
            return Err(DbError::Newer { found, known });
        }
        for version in found..known {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute_batch(MIGRATIONS[version as usize])?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", version + 1))?;
            tx.commit()?;
        }
        Ok(())
    }

    // -- sessioni e solve ----------------------------------------------------------------------

    /// Tutte le sessioni con le loro solve, e quella aperta. Se il database è vuoto nasce la
    /// prima sessione (non ancora scritta: lo fa [`save_all`](Self::save_all) o la prima solve).
    pub fn load_sessions(&self, lang: Lang, millis: bool, now: i64) -> DbResult<Sessions> {
        let mut by_session: BTreeMap<Uuid, Vec<Solve>> = BTreeMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, raw, penalty, scramble, date, comment, case_id, recon, input
             FROM solves WHERE deleted_at IS NULL ORDER BY session_id, ord, date, id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let solve = Solve {
                id: uuid_of(row.get(0)?)?,
                raw: row.get(2)?,
                penalty: Penalty::from_code(row.get(3)?),
                scramble: row.get(4)?,
                date: row.get(5)?,
                comment: row.get(6)?,
                case: row.get(7)?,
                recon: row.get(8)?,
                input: Input::from_name(&row.get::<_, String>(9)?),
            };
            by_session.entry(uuid_of(row.get(1)?)?).or_default().push(solve);
        }
        let mut sessions = Vec::new();
        let mut stmt = self.conn.prepare(
            "SELECT id, name, event, kind, training_set, training_cases, created, used, mobile
             FROM sessions WHERE deleted_at IS NULL ORDER BY position, created",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id = uuid_of(row.get(0)?)?;
            let name: String = row.get(1)?;
            let event: String = row.get(2)?;
            let kind: String = row.get(3)?;
            let cases: String = row.get(5)?;
            let mut session = Session::new(name, &event, row.get(6)?, millis);
            session.id = id;
            session.used = row.get(7)?;
            session.mobile = row.get::<_, i64>(8)? != 0;
            session.kind = SessionKind::from_name(&kind).ok_or_else(|| DbError::Corrupt(format!("tipo di sessione {kind}")))?;
            session.training = Training {
                set: row.get(4)?,
                cases: serde_json::from_str(&cases).map_err(|_| DbError::Corrupt("casi della sessione".to_owned()))?,
            };
            sessions.push(session.with_solves(by_session.remove(&id).unwrap_or_default()));
        }
        let current = self.meta("current_session")?.and_then(|text| Uuid::parse_str(&text).ok());
        Ok(Sessions::new(sessions, current, lang, millis, now))
    }

    /// Scrive nome, evento, tipo e posizione di una sessione (nuova o cambiata), non le solve.
    pub fn save_session(&self, session: &Session, position: usize, now: i64) -> DbResult<()> {
        save_session_in(&self.conn, session, position, now)
    }

    /// Scrive l'elenco delle sessioni com'è adesso (ordine, nomi, ultimo uso): le sessioni che
    /// non ci sono più diventano segnaposto, con le loro solve. Le solve delle altre non si toccano.
    pub fn save_session_list(&self, sessions: &Sessions, now: i64) -> DbResult<()> {
        let tx = self.conn.unchecked_transaction()?;
        save_session_list_in(&tx, sessions, now)?;
        tx.commit()?;
        Ok(())
    }

    /// Scrive tutto: elenco delle sessioni e ogni solve (primo avvio, import, ripristino di un
    /// backup). Le solve che non ci sono più diventano segnaposto; quelle invariate non vengono
    /// risporcate.
    pub fn save_all(&self, sessions: &Sessions, now: i64) -> DbResult<()> {
        let tx = self.conn.unchecked_transaction()?;
        save_session_list_in(&tx, sessions, now)?;
        let mut list_stmt = tx.prepare_cached("SELECT id FROM solves WHERE session_id = ?1 AND deleted_at IS NULL")?;
        let mut del_stmt = tx.prepare_cached(
            "UPDATE solves SET deleted_at = MAX(?2, updated_at + 1), updated_at = MAX(?2, updated_at + 1), dirty = 1 WHERE id = ?1 AND deleted_at IS NULL",
        )?;
        let mut upsert_stmt = tx.prepare_cached(
            "INSERT INTO solves (id, session_id, ord, raw, penalty, scramble, date, comment, case_id, recon, updated_at, deleted_at, dirty, input)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, NULL, 1, ?12)
             ON CONFLICT (id) DO UPDATE SET
                 session_id = excluded.session_id, ord = excluded.ord, raw = excluded.raw,
                 penalty = excluded.penalty, scramble = excluded.scramble, date = excluded.date,
                 comment = excluded.comment, case_id = excluded.case_id, recon = excluded.recon,
                 updated_at = MAX(excluded.updated_at, solves.updated_at + 1), deleted_at = NULL, dirty = 1,
                 input = excluded.input
             WHERE solves.session_id IS NOT excluded.session_id
                OR solves.ord IS NOT excluded.ord
                OR solves.raw IS NOT excluded.raw
                OR solves.penalty IS NOT excluded.penalty
                OR solves.scramble IS NOT excluded.scramble
                OR solves.date IS NOT excluded.date
                OR solves.comment IS NOT excluded.comment
                OR solves.case_id IS NOT excluded.case_id
                OR solves.recon IS NOT excluded.recon
                OR solves.input IS NOT excluded.input
                OR solves.deleted_at IS NOT NULL",
        )?;
        for session in sessions.all() {
            let sid = session.id.as_bytes().as_slice();
            let alive: BTreeSet<Uuid> = session.solves().iter().map(|s| s.id).collect();
            let stored: Vec<Uuid> = {
                let ids = list_stmt.query_map(params![sid], |row| row.get::<_, Vec<u8>>(0))?.collect::<Result<Vec<_>, _>>()?;
                ids.into_iter().map(uuid_of).collect::<DbResult<_>>()?
            };
            for id in stored.iter().filter(|id| !alive.contains(id)) {
                del_stmt.execute(params![id.as_bytes().as_slice(), now])?;
            }
            for (i, solve) in session.solves().iter().enumerate() {
                upsert_stmt.execute(params![
                    solve.id.as_bytes().as_slice(),
                    sid,
                    (i as i64 + 1) * ORD_STEP,
                    solve.raw,
                    solve.penalty.code(),
                    solve.scramble,
                    solve.date,
                    solve.comment,
                    solve.case,
                    solve.recon,
                    now,
                    solve.input.as_str()
                ])?;
            }
        }
        drop(upsert_stmt);
        drop(del_stmt);
        drop(list_stmt);
        tx.commit()?;
        Ok(())
    }

    /// Una solve nuova in fondo alla sua sessione (che viene segnata come usata adesso).
    pub fn append_solve(&self, session: SessionId, solve: &Solve, now: i64) -> DbResult<()> {
        let sid = session.as_bytes().as_slice();
        let tx = self.conn.unchecked_transaction()?;
        let last: Option<i64> = tx.query_row("SELECT MAX(ord) FROM solves WHERE session_id = ?1", params![sid], |row| row.get(0))?;
        tx.execute(
            "INSERT INTO solves (id, session_id, ord, raw, penalty, scramble, date, comment, case_id, recon, updated_at, dirty, input)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 1, ?12)",
            params![
                solve.id.as_bytes().as_slice(),
                sid,
                last.unwrap_or(0) + ORD_STEP,
                solve.raw,
                solve.penalty.code(),
                solve.scramble,
                solve.date,
                solve.comment,
                solve.case,
                solve.recon,
                now,
                solve.input.as_str()
            ],
        )?;
        tx.execute(
            "UPDATE sessions SET used = ?2, updated_at = MAX(?3, updated_at + 1), deleted_at = NULL, dirty = 1 WHERE id = ?1",
            params![sid, solve.date, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Penalità, commento, ricostruzione e caso di una solve che esiste già.
    pub fn update_solve(&self, solve: &Solve, now: i64) -> DbResult<bool> {
        let changed = self.conn.execute(
            "UPDATE solves SET raw = ?2, penalty = ?3, scramble = ?4, comment = ?5, case_id = ?6, recon = ?7, updated_at = MAX(?8, updated_at + 1), dirty = 1 WHERE id = ?1",
            params![solve.id.as_bytes().as_slice(), solve.raw, solve.penalty.code(), solve.scramble, solve.comment, solve.case, solve.recon, now],
        )?;
        Ok(changed == 1)
    }

    /// Elimina una solve lasciando il segnaposto.
    pub fn delete_solve(&self, id: Uuid, now: i64) -> DbResult<bool> {
        let changed = self.conn.execute(
            "UPDATE solves SET deleted_at = MAX(?2, updated_at + 1), updated_at = MAX(?2, updated_at + 1), dirty = 1 WHERE id = ?1 AND deleted_at IS NULL",
            params![id.as_bytes().as_slice(), now],
        )?;
        Ok(changed == 1)
    }

    /// Annulla un'eliminazione: la solve torna al suo posto nella sessione.
    pub fn restore_solve(&self, id: Uuid, now: i64) -> DbResult<bool> {
        let changed = self.conn.execute(
            "UPDATE solves SET deleted_at = NULL, updated_at = MAX(?2, updated_at + 1), dirty = 1 WHERE id = ?1 AND deleted_at IS NOT NULL",
            params![id.as_bytes().as_slice(), now],
        )?;
        Ok(changed == 1)
    }

    /// Segna quale sessione è aperta (vale per questo dispositivo).
    pub fn set_current_session(&self, id: SessionId) -> DbResult<()> {
        self.set_meta("current_session", &id.to_string())
    }

    /// Solve e sessioni vive, e segnaposto delle eliminazioni.
    pub fn counts(&self) -> DbResult<Counts> {
        let one = |sql: &str| -> DbResult<i64> { Ok(self.conn.query_row(sql, [], |row| row.get(0))?) };
        Ok(Counts {
            sessions: one("SELECT COUNT(*) FROM sessions WHERE deleted_at IS NULL")?,
            solves: one(
                "SELECT COUNT(*) FROM solves sv JOIN sessions s ON s.id = sv.session_id WHERE sv.deleted_at IS NULL AND s.deleted_at IS NULL",
            )?,
            deleted_sessions: one("SELECT COUNT(*) FROM sessions WHERE deleted_at IS NOT NULL")?,
            deleted_solves: one("SELECT COUNT(*) FROM solves WHERE deleted_at IS NOT NULL")?,
        })
    }

    // -- impostazioni --------------------------------------------------------------------------

    /// Tutte le impostazioni salvate.
    pub fn settings(&self) -> DbResult<BTreeMap<String, Value>> {
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
        let mut out = BTreeMap::new();
        for row in rows {
            let (key, text) = row?;
            // un valore rovinato si ignora: l'impostazione torna a quella predefinita
            if let Ok(value) = serde_json::from_str(&text) {
                out.insert(key, value);
            }
        }
        Ok(out)
    }

    pub fn set_setting(&self, key: &str, value: &Value, now: i64) -> DbResult<()> {
        let dirty: i64 = if Settings::is_device_key(key) { 0 } else { 1 };
        self.conn.execute(
            "INSERT INTO settings (key, value, updated_at, dirty) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = MAX(excluded.updated_at, settings.updated_at + 1), dirty = excluded.dirty
             WHERE settings.value IS NOT excluded.value",
            params![key, value.to_string(), now, dirty],
        )?;
        Ok(())
    }

    /// Toglie un'impostazione salvata: torna il valore predefinito.
    pub fn remove_setting(&self, key: &str) -> DbResult<()> {
        self.conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    // -- documenti (obiettivi, gare...) --------------------------------------------------------

    /// I documenti vivi di un tipo, dal più vecchio.
    pub fn records(&self, kind: &str) -> DbResult<Vec<Record>> {
        let mut stmt = self.conn.prepare("SELECT id, data FROM records WHERE kind = ?1 AND deleted_at IS NULL ORDER BY id")?;
        let rows = stmt.query_map(params![kind], |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, text) = row?;
            let data = serde_json::from_str(&text).map_err(|_| DbError::Corrupt(format!("documento {kind}")))?;
            out.push(Record { id: uuid_of(id)?, data });
        }
        Ok(out)
    }

    pub fn save_record(&self, kind: &str, record: &Record, now: i64) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO records (kind, id, data, updated_at, deleted_at, dirty) VALUES (?1, ?2, ?3, ?4, NULL, 1)
             ON CONFLICT (kind, id) DO UPDATE SET data = ?3, updated_at = MAX(?4, records.updated_at + 1), deleted_at = NULL, dirty = 1",
            params![kind, record.id.as_bytes().as_slice(), record.data.to_string(), now],
        )?;
        Ok(())
    }

    pub fn delete_record(&self, kind: &str, id: Uuid, now: i64) -> DbResult<bool> {
        let changed = self.conn.execute(
            "UPDATE records SET deleted_at = MAX(?3, updated_at + 1), updated_at = MAX(?3, updated_at + 1), dirty = 1 WHERE kind = ?1 AND id = ?2 AND deleted_at IS NULL",
            params![kind, id.as_bytes().as_slice(), now],
        )?;
        Ok(changed == 1)
    }

    // -- valori del dispositivo ----------------------------------------------------------------

    pub fn meta(&self, key: &str) -> DbResult<Option<String>> {
        Ok(self.conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |row| row.get(0)).optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> DbResult<()> {
        self.conn.execute("INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2", params![key, value])?;
        Ok(())
    }

    pub fn delete_meta(&self, key: &str) -> DbResult<()> {
        self.conn.execute("DELETE FROM meta WHERE key = ?1", params![key])?;
        Ok(())
    }

    // -- sincronizzazione ----------------------------------------------------------------------

    /// Vero se ci sono dati locali dell'utente (solve, obiettivi, gare o profilo).
    /// Una sessione vuota creata al primo avvio non conta.
    pub fn has_user_data(&self) -> DbResult<bool> {
        let count = |sql: &str| -> DbResult<i64> { Ok(self.conn.query_row(sql, [], |r| r.get(0))?) };
        Ok(count("SELECT COUNT(*) FROM solves sv JOIN sessions s ON s.id = sv.session_id WHERE sv.deleted_at IS NULL AND s.deleted_at IS NULL")? > 0
            || count("SELECT COUNT(*) FROM records WHERE deleted_at IS NULL")? > 0)
    }

    /// Quante righe locali aspettano di essere inviate al cloud (escluse le chiavi del dispositivo).
    pub fn dirty_count(&self) -> DbResult<i64> {
        let one = |sql: &str| -> DbResult<i64> { Ok(self.conn.query_row(sql, [], |r| r.get(0))?) };
        let mut settings_dirty = 0i64;
        let mut stmt = self.conn.prepare("SELECT key FROM settings WHERE dirty = 1")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let key: String = row.get(0)?;
            if !Settings::is_device_key(&key) {
                settings_dirty += 1;
            }
        }
        Ok(one("SELECT COUNT(*) FROM sessions WHERE dirty = 1")?
            + one("SELECT COUNT(*) FROM solves WHERE dirty = 1")?
            + one("SELECT COUNT(*) FROM records WHERE dirty = 1")?
            + settings_dirty)
    }

    /// Segna tutte le righe sincronizzabili come da inviare (es. al primo accesso o dopo un cambio).
    pub fn mark_all_dirty(&self) -> DbResult<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("UPDATE sessions SET dirty = 1", [])?;
        tx.execute("UPDATE solves SET dirty = 1", [])?;
        tx.execute("UPDATE records SET dirty = 1", [])?;
        let mut stmt = tx.prepare("SELECT key FROM settings")?;
        let keys: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        drop(stmt);
        for key in keys {
            let dirty: i64 = if Settings::is_device_key(&key) { 0 } else { 1 };
            tx.execute("UPDATE settings SET dirty = ?2 WHERE key = ?1", params![key, dirty])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Raccoglie fino a `limit` righe locali modificate (`dirty = 1`), mettendo sempre prima le
    /// sessioni (e allegando la sessione di ogni solve nel blocco, per la chiave esterna).
    pub fn dirty_batch(&self, limit: usize) -> DbResult<SyncBatch> {
        let limit = limit.clamp(1, 500) as i64;
        let mut batch = SyncBatch::default();

        // 1. Sessioni dirty
        let mut seen_sessions = BTreeSet::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, name, event, kind, training_set, training_cases, position, created, used, updated_at, deleted_at, mobile
                 FROM sessions WHERE dirty = 1 ORDER BY updated_at ASC LIMIT ?1",
            )?;
            let mut rows = stmt.query(params![limit])?;
            while let Some(row) = rows.next()? {
                let s = read_sync_session(row)?;
                seen_sessions.insert(s.id);
                batch.sessions.push(s);
            }
        }

        // 2. Solve dirty (e le loro sessioni se non già nel blocco e ancora dirty)
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, session_id, ord, raw, penalty, scramble, date, comment, case_id, recon, updated_at, deleted_at, input
                 FROM solves WHERE dirty = 1 ORDER BY updated_at ASC LIMIT ?1",
            )?;
            let mut rows = stmt.query(params![limit])?;
            while let Some(row) = rows.next()? {
                batch.solves.push(SyncSolve {
                    id: uuid_of(row.get(0)?)?,
                    session_id: uuid_of(row.get(1)?)?,
                    ord: row.get(2)?,
                    raw: row.get(3)?,
                    penalty: row.get(4)?,
                    scramble: row.get(5)?,
                    date: row.get(6)?,
                    comment: row.get(7)?,
                    case_id: row.get(8)?,
                    recon: row.get(9)?,
                    updated_at: row.get(10)?,
                    deleted_at: row.get(11)?,
                    input: row.get(12)?,
                });
            }
        }
        // Allega ogni sessione referenziata da una solve se non è già nel blocco
        for solve in &batch.solves {
            if seen_sessions.insert(solve.session_id) {
                let mut stmt = self.conn.prepare(
                    "SELECT id, name, event, kind, training_set, training_cases, position, created, used, updated_at, deleted_at, mobile
                     FROM sessions WHERE id = ?1",
                )?;
                if let Some(s) = stmt.query_row(params![solve.session_id.as_bytes().as_slice()], |row| Ok(read_sync_session(row))).optional()? {
                    batch.sessions.push(s?);
                }
            }
        }

        // 3. Impostazioni dirty (solo chiavi sincronizzabili; pulisce eventuali chiavi del dispositivo)
        {
            let mut device_keys = Vec::new();
            let mut stmt = self.conn.prepare("SELECT key, value, updated_at FROM settings WHERE dirty = 1 ORDER BY updated_at ASC")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let key: String = row.get(0)?;
                if Settings::is_device_key(&key) {
                    device_keys.push(key);
                    continue;
                }
                if batch.settings.len() >= limit as usize {
                    continue;
                }
                let text: String = row.get(1)?;
                if let Ok(value) = serde_json::from_str(&text) {
                    batch.settings.push(SyncSetting { key, value, updated_at: row.get(2)? });
                }
            }
            drop(rows);
            drop(stmt);
            if !device_keys.is_empty() {
                let tx = self.conn.unchecked_transaction()?;
                for key in device_keys {
                    tx.execute("UPDATE settings SET dirty = 0 WHERE key = ?1", params![key])?;
                }
                tx.commit()?;
            }
        }

        // 4. Documenti dirty (obiettivi, gare, profilo)
        {
            let mut stmt = self.conn.prepare(
                "SELECT kind, id, data, updated_at, deleted_at FROM records WHERE dirty = 1 ORDER BY updated_at ASC",
            )?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let kind: String = row.get(0)?;
                let id = uuid_of(row.get(1)?)?;
                let text: String = row.get(2)?;
                // un documento rovinato si salta per non bloccare la sincronizzazione del resto
                if let Ok(data) = serde_json::from_str(&text) {
                    batch.records.push(SyncRecord { kind, id, data, updated_at: row.get(3)?, deleted_at: row.get(4)? });
                    if batch.records.len() >= limit as usize {
                        break;
                    }
                }
            }
        }

        Ok(batch)
    }

    /// Segna come sincronizzate (`dirty = 0`) le righe appena inviate, solo se `updated_at`
    /// non è cambiato nel frattempo (una modifica fatta mentre il push era in corso resta dirty).
    pub fn clear_dirty(&self, batch: &SyncBatch) -> DbResult<()> {
        let tx = self.conn.unchecked_transaction()?;
        for s in &batch.sessions {
            tx.execute(
                "UPDATE sessions SET dirty = 0 WHERE id = ?1 AND updated_at = ?2",
                params![s.id.as_bytes().as_slice(), s.updated_at],
            )?;
        }
        for s in &batch.solves {
            tx.execute(
                "UPDATE solves SET dirty = 0 WHERE id = ?1 AND updated_at = ?2",
                params![s.id.as_bytes().as_slice(), s.updated_at],
            )?;
        }
        for s in &batch.settings {
            tx.execute(
                "UPDATE settings SET dirty = 0 WHERE key = ?1 AND updated_at = ?2",
                params![s.key, s.updated_at],
            )?;
        }
        for r in &batch.records {
            tx.execute(
                "UPDATE records SET dirty = 0 WHERE kind = ?1 AND id = ?2 AND updated_at = ?3",
                params![r.kind, r.id.as_bytes().as_slice(), r.updated_at],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Applica una pagina ricevuta dal cloud (`dirty = 0`) con la stessa regola di conflitto del
    /// server (vince `updated_at` maggiore; a parità vince l'eliminazione) e aggiorna il cursore.
    /// Restituisce quante righe locali sono cambiate.
    pub fn apply_remote(&self, batch: &SyncBatch, next_cursor: i64) -> DbResult<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut applied = 0usize;

        for s in &batch.sessions {
            let cases = serde_json::to_string(&s.training_cases).unwrap_or_else(|_| "[]".to_owned());
            applied += tx.execute(
                "INSERT INTO sessions (id, name, event, kind, training_set, training_cases, position, created, used, updated_at, deleted_at, dirty, mobile)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, ?12)
                 ON CONFLICT (id) DO UPDATE SET
                     name = excluded.name, event = excluded.event, kind = excluded.kind,
                     training_set = excluded.training_set, training_cases = excluded.training_cases,
                     position = excluded.position, created = excluded.created, used = excluded.used,
                     updated_at = excluded.updated_at, deleted_at = excluded.deleted_at, dirty = 0,
                     mobile = CASE WHEN excluded.mobile != 0 THEN 1 ELSE sessions.mobile END
                 WHERE excluded.updated_at > sessions.updated_at
                    OR (excluded.updated_at = sessions.updated_at AND excluded.deleted_at IS NOT NULL AND sessions.deleted_at IS NULL)",
                params![
                    s.id.as_bytes().as_slice(),
                    s.name,
                    s.event,
                    s.kind,
                    s.training_set,
                    cases,
                    s.position,
                    s.created,
                    s.used,
                    s.updated_at,
                    s.deleted_at,
                    i64::from(s.mobile)
                ],
            )?;
        }

        for s in &batch.solves {
            applied += tx.execute(
                "INSERT INTO solves (id, session_id, ord, raw, penalty, scramble, date, comment, case_id, recon, updated_at, deleted_at, dirty, input)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0, ?13)
                 ON CONFLICT (id) DO UPDATE SET
                     session_id = excluded.session_id, ord = excluded.ord, raw = excluded.raw,
                     penalty = excluded.penalty, scramble = excluded.scramble, date = excluded.date,
                     comment = excluded.comment, case_id = excluded.case_id, recon = excluded.recon,
                     updated_at = excluded.updated_at, deleted_at = excluded.deleted_at, dirty = 0,
                     input = CASE WHEN excluded.input = '' THEN solves.input ELSE excluded.input END
                 WHERE excluded.updated_at > solves.updated_at
                    OR (excluded.updated_at = solves.updated_at AND excluded.deleted_at IS NOT NULL AND solves.deleted_at IS NULL)",
                params![
                    s.id.as_bytes().as_slice(),
                    s.session_id.as_bytes().as_slice(),
                    s.ord,
                    s.raw,
                    s.penalty,
                    s.scramble,
                    s.date,
                    s.comment,
                    s.case_id,
                    s.recon,
                    s.updated_at,
                    s.deleted_at,
                    s.input
                ],
            )?;
        }

        for s in &batch.settings {
            if Settings::is_device_key(&s.key) {
                continue;
            }
            applied += tx.execute(
                "INSERT INTO settings (key, value, updated_at, dirty) VALUES (?1, ?2, ?3, 0)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, dirty = 0
                 WHERE excluded.updated_at > settings.updated_at",
                params![s.key, s.value.to_string(), s.updated_at],
            )?;
        }

        for r in &batch.records {
            applied += tx.execute(
                "INSERT INTO records (kind, id, data, updated_at, deleted_at, dirty) VALUES (?1, ?2, ?3, ?4, ?5, 0)
                 ON CONFLICT (kind, id) DO UPDATE SET
                     data = excluded.data, updated_at = excluded.updated_at, deleted_at = excluded.deleted_at, dirty = 0
                 WHERE excluded.updated_at > records.updated_at
                    OR (excluded.updated_at = records.updated_at AND excluded.deleted_at IS NOT NULL AND records.deleted_at IS NULL)",
                params![r.kind, r.id.as_bytes().as_slice(), r.data.to_string(), r.updated_at, r.deleted_at],
            )?;
        }

        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('sync_cursor', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
            params![next_cursor.to_string()],
        )?;
        tx.commit()?;
        Ok(applied)
    }

    /// Svuota tutti i dati sincronizzabili sul dispositivo (cambio account o uscita con pulizia),
    /// conservando le impostazioni del dispositivo (scala, Stackmat, sfondo, colonne).
    pub fn clear_synced_data(&self) -> DbResult<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM solves", [])?;
        tx.execute("DELETE FROM sessions", [])?;
        tx.execute("DELETE FROM records", [])?;
        let mut stmt = tx.prepare("SELECT key FROM settings")?;
        let keys: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        drop(stmt);
        for key in keys {
            if !Settings::is_device_key(&key) {
                tx.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
            }
        }
        for key in [
            "current_session",
            "sync_user_id",
            "sync_cursor",
            "sync_last_at",
            "avatar_hash",
            "avatar_updated_at",
            "avatar_dirty",
            "avatar_path",
            "avatar_pending_path",
            "avatar_pending_hash",
            "avatar_pending_updated_at",
        ] {
            tx.execute("DELETE FROM meta WHERE key = ?1", params![key])?;
        }
        tx.execute("DELETE FROM meta WHERE key LIKE 'mobile\\_last\\_session\\_%' ESCAPE '\\'", [])?;
        tx.commit()?;
        Ok(())
    }
}

fn read_sync_session(row: &rusqlite::Row<'_>) -> DbResult<SyncSession> {
    let cases_text: String = row.get(5)?;
    let training_cases = serde_json::from_str(&cases_text).unwrap_or_default();
    Ok(SyncSession {
        id: uuid_of(row.get(0)?)?,
        name: row.get(1)?,
        event: row.get(2)?,
        kind: row.get(3)?,
        training_set: row.get(4)?,
        training_cases,
        position: row.get(6)?,
        created: row.get(7)?,
        used: row.get(8)?,
        updated_at: row.get(9)?,
        deleted_at: row.get(10)?,
        mobile: row.get::<_, i64>(11)? != 0,
    })
}

fn save_session_list_in(conn: &Connection, sessions: &Sessions, now: i64) -> DbResult<()> {
    let alive: BTreeSet<Uuid> = sessions.all().iter().map(|s| s.id).collect();
    let stored: Vec<Uuid> = {
        let mut stmt = conn.prepare("SELECT id FROM sessions WHERE deleted_at IS NULL")?;
        let ids = stmt.query_map([], |row| row.get::<_, Vec<u8>>(0))?.collect::<Result<Vec<_>, _>>()?;
        ids.into_iter().map(uuid_of).collect::<DbResult<_>>()?
    };
    for id in stored.iter().filter(|id| !alive.contains(id)) {
        let id = id.as_bytes().as_slice();
        conn.execute(
            "UPDATE sessions SET deleted_at = MAX(?2, updated_at + 1), updated_at = MAX(?2, updated_at + 1), dirty = 1 WHERE id = ?1",
            params![id, now],
        )?;
        conn.execute(
            "UPDATE solves SET deleted_at = MAX(?2, updated_at + 1), updated_at = MAX(?2, updated_at + 1), dirty = 1 WHERE session_id = ?1 AND deleted_at IS NULL",
            params![id, now],
        )?;
    }
    for (position, session) in sessions.all().iter().enumerate() {
        save_session_in(conn, session, position, now)?;
    }
    conn.execute(
        "INSERT INTO meta (key, value) VALUES ('current_session', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
        params![sessions.current_id().to_string()],
    )?;
    Ok(())
}

fn save_session_in(conn: &Connection, session: &Session, position: usize, now: i64) -> DbResult<()> {
    conn.execute(
        "INSERT INTO sessions (id, name, event, kind, training_set, training_cases, position, created, used, updated_at, deleted_at, dirty, mobile)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, 1, ?11)
         ON CONFLICT (id) DO UPDATE SET
             name = excluded.name, event = excluded.event, kind = excluded.kind,
             training_set = excluded.training_set, training_cases = excluded.training_cases,
             position = excluded.position, created = excluded.created, used = excluded.used,
             updated_at = MAX(excluded.updated_at, sessions.updated_at + 1), deleted_at = NULL, dirty = 1,
             mobile = excluded.mobile
         WHERE sessions.name IS NOT excluded.name
            OR sessions.event IS NOT excluded.event
            OR sessions.kind IS NOT excluded.kind
            OR sessions.training_set IS NOT excluded.training_set
            OR sessions.training_cases IS NOT excluded.training_cases
            OR sessions.position IS NOT excluded.position
            OR sessions.created IS NOT excluded.created
            OR sessions.used IS NOT excluded.used
            OR sessions.mobile IS NOT excluded.mobile
            OR sessions.deleted_at IS NOT NULL",
        params![
            session.id.as_bytes().as_slice(),
            session.name,
            session.event,
            session.kind.as_str(),
            session.training.set,
            serde_json::to_string(&session.training.cases).expect("lista di testi"),
            position as i64,
            session.created,
            session.used,
            now,
            i64::from(session.mobile)
        ],
    )?;
    Ok(())
}

/// Righe serializzabili scambiate con `sync_push_v1` e `sync_pull_v1`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncSession {
    pub id: Uuid,
    pub name: String,
    pub event: String,
    pub kind: String,
    pub training_set: String,
    pub training_cases: Vec<String>,
    pub position: i64,
    pub created: i64,
    pub used: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    #[serde(default)]
    pub mobile: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncSolve {
    pub id: Uuid,
    pub session_id: Uuid,
    pub ord: i64,
    pub raw: i64,
    pub penalty: i64,
    pub scramble: String,
    pub date: i64,
    pub comment: String,
    pub case_id: String,
    pub recon: String,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    /// Come è stata cronometrata (`Input`, vuoto = sconosciuto). Il cloud non lo conosce
    /// ancora: in ricezione manca e vale vuoto, che non cancella il valore locale.
    #[serde(default)]
    pub input: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncSetting {
    pub key: String,
    pub value: Value,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncRecord {
    pub kind: String,
    pub id: Uuid,
    pub data: Value,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncBatch {
    pub sessions: Vec<SyncSession>,
    pub solves: Vec<SyncSolve>,
    pub settings: Vec<SyncSetting>,
    pub records: Vec<SyncRecord>,
}

impl SyncBatch {
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.solves.is_empty() && self.settings.is_empty() && self.records.is_empty()
    }

    pub fn len(&self) -> usize {
        self.sessions.len() + self.solves.len() + self.settings.len() + self.records.len()
    }
}

/// Quante righe ci sono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub sessions: i64,
    pub solves: i64,
    pub deleted_sessions: i64,
    pub deleted_solves: i64,
}

fn backup_path(path: &Path, version: i64) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".v{version}.bak"));
    path.with_file_name(name)
}
