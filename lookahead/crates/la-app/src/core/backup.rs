//! Backup e ripristino: tutto in un file JSON (sessioni con le solve, impostazioni, obiettivi,
//! gare, profilo, immagine del profilo e immagine di sfondo). Si ripristinano anche i backup
//! dell'app Python (formato `cstimerpro`), con profilo, obiettivi e immagini se li contengono.
//!
//! Le immagini stanno nel file in base64, nella stessa forma dell'app Python
//! (`files.avatar` e `files.background`, ognuna con `name` e `data`); quelle oltre
//! [`images::BACKGROUND_MAX`] restano fuori e [`Core::backup_left_out`] lo dice.
//!
//! Il ripristino sostituisce le parti che il file contiene e lascia com'è ciò che non contiene.
//! Con il profilo torna anche la sua immagine: se il backup ha il profilo ma non l'immagine,
//! l'immagine di adesso si toglie (come nell'app Python).
//! Prima di toccare qualcosa lo stato attuale viene scritto in un file accanto al database
//! (`prima-del-ripristino-<istante>.json`): un ripristino sbagliato si può sempre disfare.

use la_core::model::{Input, Session, SessionKind, Sessions, Solve, Training};
use la_core::settings::Settings;
use la_core::undo::UndoStack;
use la_core::competition::Round;
use la_core::{Penalty, events};
use la_store::db::Record;
use la_store::legacy;
use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::goals::goal_json;
use super::images::{self, ImageError, Slot};
use super::personal::ProfileDoc;
use super::{Boot, Core, CoreResult, db_err, now_ms};

/// Il nome del formato nel file.
pub const FORMAT: &str = "lookahead";
pub const VERSION: i64 = 1;

/// Quello che un ripristino ha rimesso.
#[derive(Clone, Debug, Serialize)]
pub struct Restored {
    pub sessions: usize,
    pub solves: usize,
    pub goals: usize,
    pub rounds: usize,
    pub settings: bool,
    /// Nome e bio del profilo rimessi (con la sua immagine, o senza se il backup non l'aveva).
    pub profile: bool,
    /// Immagine di sfondo rimessa.
    pub background: bool,
    /// Immagini del backup che non si sono potute rimettere, con il motivo.
    pub left_out: Vec<String>,
    /// Dove è stata scritta la copia dello stato di prima (vuoto con il database in memoria).
    pub safety_copy: String,
    pub boot: Boot,
}

/// Le chiavi delle immagini dentro `files`, come nei backup dell'app Python.
const FILE_KEYS: [(Slot, &str); 2] = [(Slot::Profile, "avatar"), (Slot::Background, "background")];

/// Un'immagine del backup (`files.<key>.data`, in base64): i suoi byte, o perché non si può
/// usare. `None` se il backup non la contiene.
fn image_part(data: &Value, slot: Slot, key: &str) -> Option<Result<Vec<u8>, ImageError>> {
    let text = data.get("files")?.get(key)?.get("data")?.as_str()?;
    Some(images::from_base64(text, slot.max_bytes()))
}

fn session_json(session: &Session) -> Value {
    json!({
        "id": session.id.to_string(),
        "name": session.name,
        "event": session.event,
        "kind": session.kind.as_str(),
        "created": session.created,
        "used": session.used,
        "mobile": session.mobile,
        "training": { "set": session.training.set, "cases": session.training.cases },
        // una solve: [id, tempo, penalità, scramble, data, commento, caso, ricostruzione]
        "solves": session.solves().iter().map(|s| json!([s.id.to_string(), s.raw, s.penalty.code(), s.scramble, s.date, s.comment, s.case, s.recon, s.input.as_str()])).collect::<Vec<_>>(),
    })
}

/// Una sessione del backup; `None` se manca qualcosa o è del tipo sbagliato.
fn session_from_json(data: &Value, millis: bool) -> Option<Session> {
    let text = |key: &str| data.get(key).and_then(Value::as_str);
    let event = events::find_event(text("event")?)?.id;
    let mut solves = Vec::new();
    for item in data.get("solves")?.as_array()? {
        let a = item.as_array()?;
        let field = |i: usize| a.get(i).and_then(Value::as_str).unwrap_or_default().to_owned();
        solves.push(Solve {
            id: Uuid::parse_str(a.first()?.as_str()?).ok()?,
            raw: a.get(1)?.as_i64()?,
            penalty: Penalty::from_code(a.get(2)?.as_i64()?),
            scramble: field(3),
            date: a.get(4)?.as_i64()?,
            comment: field(5),
            case: field(6),
            recon: field(7),
            // nei backup fatti prima dell'origine manca: sconosciuta
            input: Input::from_name(&field(8)),
        });
    }
    let mut session = Session::new(text("name")?, event, data.get("created")?.as_i64()?, millis);
    session.id = Uuid::parse_str(text("id")?).ok()?;
    session.used = data.get("used").and_then(Value::as_i64).unwrap_or(session.created);
    session.kind = text("kind").and_then(SessionKind::from_name).unwrap_or_default();
    session.mobile = data.get("mobile").and_then(Value::as_bool).unwrap_or(false);
    if let Some(training) = data.get("training") {
        session.training = Training {
            set: training.get("set").and_then(Value::as_str).unwrap_or_default().to_owned(),
            cases: training.get("cases").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default(),
        };
    }
    Some(session.with_solves(solves))
}

impl Core {
    /// Tutti i dati in un testo JSON.
    pub fn export_backup(&self) -> CoreResult<String> {
        let documents = |kind: &str| -> CoreResult<Vec<Value>> {
            Ok(self.db.records(kind).map_err(db_err)?.into_iter().map(|r| json!({ "id": r.id.to_string(), "data": r.data })).collect())
        };
        // le impostazioni del dispositivo (scala, microfono, percorsi) restano sul dispositivo
        let settings: Map<String, Value> = self.settings.values().iter().filter(|(k, _)| !Settings::is_device_key(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        let profile = serde_json::to_value(self.profile_doc()?).map_err(|e| e.to_string())?;
        let mut files = Map::new();
        for (slot, key) in FILE_KEYS {
            // le immagini troppo grandi restano fuori: lo dice `backup_left_out`
            if self.images.size(slot).is_some_and(|size| size <= images::BACKGROUND_MAX)
                && let Some((name, bytes)) = self.images.read(slot)
            {
                files.insert(key.to_owned(), json!({ "name": name, "data": images::to_base64(&bytes) }));
            }
        }
        let backup = json!({
            "format": FORMAT,
            "version": VERSION,
            "exported": now_ms(),
            "current": self.sessions.current_id().to_string(),
            "sessions": self.sessions.all().iter().map(session_json).collect::<Vec<_>>(),
            "settings": settings,
            "goals": documents("goal")?,
            "rounds": documents("round")?,
            "profile": profile,
            "files": files,
        });
        serde_json::to_string(&backup).map_err(|e| e.to_string())
    }

    /// Le immagini che il backup lascia fuori perché troppo grandi, già scritte: "immagine di
    /// sfondo (31 MB)". Vuoto se nel backup c'è tutto.
    pub fn backup_left_out(&self) -> Vec<String> {
        let lang = self.settings.lang();
        FILE_KEYS
            .iter()
            .filter_map(|&(slot, _)| {
                let size = self.images.size(slot).filter(|&size| size > images::BACKGROUND_MAX)?;
                Some(format!("{} ({} MB)", slot.label(lang), size.div_ceil(1024 * 1024)))
            })
            .collect()
    }

    /// Scrive lo stato attuale accanto al database, prima di un ripristino.
    fn safety_copy(&self) -> CoreResult<String> {
        let Some(dir) = &self.data_dir else { return Ok(String::new()) };
        let path = dir.join(format!("prima-del-ripristino-{}.json", now_ms()));
        std::fs::write(&path, self.export_backup()?).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// Rimette i dati di un backup (di questa app o dell'app Python).
    pub fn restore_backup(&mut self, text: &str) -> CoreResult<Restored> {
        self.idle()?;
        if self.round.is_some() {
            return Err(self.tr("Finisci prima la gara", "Finish the competition first").to_owned());
        }
        let not_backup = || self.tr("Il file non è un backup di Look Ahead", "The file is not a Look Ahead backup").to_owned();
        let data: Value = serde_json::from_str(text).map_err(|_| not_backup())?;
        let now = now_ms();
        let (lang, millis) = (self.settings.lang(), self.millis());

        // prima si legge tutto: se il file non va, non si tocca niente
        let mut legacy_rounds: Option<Vec<Round>> = None;
        // il profilo (nome, bio, WCA, vetrina...), se il backup lo ha
        let profile: Option<ProfileDoc>;
        let format = data.get("format").and_then(Value::as_str).unwrap_or_default();
        let (sessions, current, goals, rounds, settings): (Option<Vec<Session>>, Option<Uuid>, Option<Vec<Record>>, Option<Vec<Record>>, Option<Settings>) = if format == FORMAT {
            profile = data.get("profile").filter(|p| p.is_object()).map(ProfileDoc::from_value);
            let sessions = match data.get("sessions").and_then(Value::as_array) {
                Some(list) => Some(list.iter().map(|s| session_from_json(s, millis)).collect::<Option<Vec<_>>>().ok_or_else(not_backup)?),
                None => None,
            };
            let documents = |key: &str| -> Option<Vec<Record>> {
                let list = data.get(key)?.as_array()?;
                Some(list.iter().filter_map(|d| Some(Record { id: Uuid::parse_str(d.get("id")?.as_str()?).ok()?, data: d.get("data")?.clone() })).collect())
            };
            let settings = data.get("settings").and_then(Value::as_object).map(|saved| {
                let mut settings = Settings::default();
                settings.update_from(saved);
                settings
            });
            let current = data.get("current").and_then(Value::as_str).and_then(|id| Uuid::parse_str(id).ok());
            (sessions, current, documents("goals"), documents("rounds"), settings)
        } else {
            // un backup dell'app Python: sessioni, più impostazioni, gare, profilo e obiettivi se ci sono
            let (legacy_data, document) = legacy::parse_backup(text, lang, millis, now).map_err(|_| not_backup())?;
            legacy_rounds = document.get("competitions").and_then(|c| legacy::parse_competitions(c).ok()).map(|c| c.rounds);
            let settings = document.get("settings").filter(|s| s.is_object()).map(Settings::from_legacy);
            // "personal": nome, bio e obiettivi (quelli scaduti di prima del 2026-11 vanno in archivio)
            let personal = document.get("personal").and_then(|p| legacy::parse_personal(p, now).ok());
            let goals = personal.as_ref().map(|p| p.goals.iter().map(|goal| Record { id: goal.id, data: goal_json(goal) }).collect());
            profile = personal.map(|p| ProfileDoc { name: p.name, bio: p.bio, ..Default::default() });
            (Some(legacy_data.sessions), legacy_data.current, goals, None, settings)
        };
        // le immagini hanno la stessa forma nei due formati
        let avatar = image_part(&data, Slot::Profile, "avatar");
        let background = image_part(&data, Slot::Background, "background");
        if sessions.as_ref().is_none_or(Vec::is_empty) && goals.is_none() && rounds.is_none() && settings.is_none() && legacy_rounds.is_none() && profile.is_none() && background.is_none() {
            return Err(not_backup());
        }

        let safety_copy = self.safety_copy()?;
        let mut restored =
            Restored { sessions: 0, solves: 0, goals: 0, rounds: 0, settings: false, profile: false, background: false, left_out: Vec::new(), safety_copy, boot: self.boot() };
        if let Some(mut settings) = settings {
            // quelle del dispositivo non si toccano
            for (key, value) in self.settings.values().clone() {
                if Settings::is_device_key(&key) {
                    settings.set(&key, value);
                }
            }
            for (key, value) in settings.values() {
                self.db.set_setting(key, value, now).map_err(db_err)?;
            }
            self.settings = settings;
            restored.settings = true;
        }
        if let Some(sessions) = sessions.filter(|list| !list.is_empty()) {
            restored.sessions = sessions.len();
            restored.solves = sessions.iter().map(|s| s.solves().len()).sum();
            self.sessions = Sessions::new(sessions, current, self.settings.lang(), self.millis(), now);
            self.db.save_all(&self.sessions, now).map_err(db_err)?;
        }
        for (kind, documents, count) in [("goal", goals, &mut restored.goals), ("round", rounds, &mut restored.rounds)] {
            let Some(documents) = documents else { continue };
            for old in self.db.records(kind).map_err(db_err)? {
                self.db.delete_record(kind, old.id, now).map_err(db_err)?;
            }
            for document in &documents {
                self.db.save_record(kind, document, now).map_err(db_err)?;
            }
            *count = documents.len();
        }
        if let Some(rounds) = legacy_rounds {
            restored.rounds = self.import_rounds(&rounds)?;
        }
        if let Some(doc) = profile {
            self.save_profile_doc(doc)?;
            restored.profile = true;
            // con il profilo torna la sua immagine; un'immagine che non si può usare lascia quella di adesso
            let put = match avatar {
                None => self.images.remove(Slot::Profile),
                Some(bytes) => bytes.and_then(|bytes| self.images.put(Slot::Profile, &bytes).map(|_| ())),
            };
            match put {
                Ok(()) => self.mark_avatar_dirty(now),
                Err(e) => restored.left_out.push(self.left_out_line(Slot::Profile, &e)),
            }
        }
        if let Some(bytes) = background {
            match bytes.and_then(|bytes| self.images.put(Slot::Background, &bytes)) {
                Ok(_) => restored.background = true,
                Err(e) => restored.left_out.push(self.left_out_line(Slot::Background, &e)),
            }
        }
        // `bg_image` è del dispositivo: non viene dal backup, dice il file che c'è adesso
        self.sync_background_setting()?;
        self.sessions.set_millis(self.millis());
        self.sessions.set_lang(self.settings.lang());
        self.load_goals()?;
        self.undo = UndoStack::new();
        self.configure_timer();
        self.reset_scrambles();
        self.refresh_idle_text();
        self.timer.take_events();
        restored.boot = self.boot();
        Ok(restored)
    }
}
