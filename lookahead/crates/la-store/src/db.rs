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

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use la_core::model::{Lang, Session, SessionId, SessionKind, Sessions, Solve, Training};
use la_core::value::Penalty;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use uuid::Uuid;

/// Ogni voce porta lo schema dalla versione del suo indice alla successiva. Si aggiunge in
/// fondo, non si modifica mai una migrazione già rilasciata.
const MIGRATIONS: [&str; 1] = ["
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
"];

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
        // millisecondo e resta al sicuro da una chiusura improvvisa dell'app
        self.conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;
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
            "SELECT id, session_id, raw, penalty, scramble, date, comment, case_id, recon
             FROM solves WHERE deleted_at IS NULL ORDER BY session_id, ord",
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
            };
            by_session.entry(uuid_of(row.get(1)?)?).or_default().push(solve);
        }
        let mut sessions = Vec::new();
        let mut stmt = self.conn.prepare(
            "SELECT id, name, event, kind, training_set, training_cases, created, used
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
        let alive: Vec<Uuid> = sessions.all().iter().map(|s| s.id).collect();
        let stored: Vec<Uuid> = {
            let mut stmt = tx.prepare("SELECT id FROM sessions WHERE deleted_at IS NULL")?;
            let ids = stmt.query_map([], |row| row.get::<_, Vec<u8>>(0))?.collect::<Result<Vec<_>, _>>()?;
            ids.into_iter().map(uuid_of).collect::<DbResult<_>>()?
        };
        for id in stored.iter().filter(|id| !alive.contains(id)) {
            let id = id.as_bytes().as_slice();
            tx.execute("UPDATE sessions SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1", params![id, now])?;
            tx.execute("UPDATE solves SET deleted_at = ?2, updated_at = ?2 WHERE session_id = ?1 AND deleted_at IS NULL", params![id, now])?;
        }
        for (position, session) in sessions.all().iter().enumerate() {
            save_session_in(&tx, session, position, now)?;
        }
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('current_session', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1",
            params![sessions.current_id().to_string()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Scrive tutto: elenco delle sessioni e ogni solve (primo avvio, import, ripristino di un
    /// backup). Le solve che non ci sono più diventano segnaposto.
    pub fn save_all(&self, sessions: &Sessions, now: i64) -> DbResult<()> {
        self.save_session_list(sessions, now)?;
        let tx = self.conn.unchecked_transaction()?;
        for session in sessions.all() {
            let sid = session.id.as_bytes().as_slice();
            tx.execute("UPDATE solves SET deleted_at = ?2, updated_at = ?2 WHERE session_id = ?1 AND deleted_at IS NULL", params![sid, now])?;
            let mut stmt = tx.prepare_cached(
                "INSERT INTO solves (id, session_id, ord, raw, penalty, scramble, date, comment, case_id, recon, updated_at, deleted_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, NULL)
                 ON CONFLICT (id) DO UPDATE SET session_id = ?2, ord = ?3, raw = ?4, penalty = ?5, scramble = ?6, date = ?7,
                     comment = ?8, case_id = ?9, recon = ?10, updated_at = ?11, deleted_at = NULL",
            )?;
            for (i, solve) in session.solves().iter().enumerate() {
                stmt.execute(params![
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
                    now
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Una solve nuova in fondo alla sua sessione (che viene segnata come usata adesso).
    pub fn append_solve(&self, session: SessionId, solve: &Solve, now: i64) -> DbResult<()> {
        let sid = session.as_bytes().as_slice();
        let tx = self.conn.unchecked_transaction()?;
        let last: Option<i64> = tx.query_row("SELECT MAX(ord) FROM solves WHERE session_id = ?1", params![sid], |row| row.get(0))?;
        tx.execute(
            "INSERT INTO solves (id, session_id, ord, raw, penalty, scramble, date, comment, case_id, recon, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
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
                now
            ],
        )?;
        tx.execute("UPDATE sessions SET used = ?2, updated_at = ?3 WHERE id = ?1", params![sid, solve.date, now])?;
        tx.commit()?;
        Ok(())
    }

    /// Penalità, commento, ricostruzione e caso di una solve che esiste già.
    pub fn update_solve(&self, solve: &Solve, now: i64) -> DbResult<bool> {
        let changed = self.conn.execute(
            "UPDATE solves SET raw = ?2, penalty = ?3, scramble = ?4, comment = ?5, case_id = ?6, recon = ?7, updated_at = ?8 WHERE id = ?1",
            params![solve.id.as_bytes().as_slice(), solve.raw, solve.penalty.code(), solve.scramble, solve.comment, solve.case, solve.recon, now],
        )?;
        Ok(changed == 1)
    }

    /// Elimina una solve lasciando il segnaposto.
    pub fn delete_solve(&self, id: Uuid, now: i64) -> DbResult<bool> {
        let changed = self.conn.execute(
            "UPDATE solves SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
            params![id.as_bytes().as_slice(), now],
        )?;
        Ok(changed == 1)
    }

    /// Annulla un'eliminazione: la solve torna al suo posto nella sessione.
    pub fn restore_solve(&self, id: Uuid, now: i64) -> DbResult<bool> {
        let changed = self.conn.execute(
            "UPDATE solves SET deleted_at = NULL, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NOT NULL",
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
            solves: one("SELECT COUNT(*) FROM solves WHERE deleted_at IS NULL")?,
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
        self.conn.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = ?2, updated_at = ?3",
            params![key, value.to_string(), now],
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
            "INSERT INTO records (kind, id, data, updated_at, deleted_at) VALUES (?1, ?2, ?3, ?4, NULL)
             ON CONFLICT (kind, id) DO UPDATE SET data = ?3, updated_at = ?4, deleted_at = NULL",
            params![kind, record.id.as_bytes().as_slice(), record.data.to_string(), now],
        )?;
        Ok(())
    }

    pub fn delete_record(&self, kind: &str, id: Uuid, now: i64) -> DbResult<bool> {
        let changed = self.conn.execute(
            "UPDATE records SET deleted_at = ?3, updated_at = ?3 WHERE kind = ?1 AND id = ?2 AND deleted_at IS NULL",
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
}

fn save_session_in(conn: &Connection, session: &Session, position: usize, now: i64) -> DbResult<()> {
    conn.execute(
        "INSERT INTO sessions (id, name, event, kind, training_set, training_cases, position, created, used, updated_at, deleted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL)
         ON CONFLICT (id) DO UPDATE SET name = ?2, event = ?3, kind = ?4, training_set = ?5, training_cases = ?6,
             position = ?7, created = ?8, used = ?9, updated_at = ?10, deleted_at = NULL",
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
            now
        ],
    )?;
    Ok(())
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
