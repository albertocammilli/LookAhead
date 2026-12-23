//! Solve, sessioni e l'elenco delle sessioni (senza salvataggio: quello è di `la-store`).
//!
//! Una sessione tiene le sue statistiche sempre allineate alle solve: ogni modifica passa dai
//! metodi di [`Session`], che ricalcolano solo le medie toccate.

use std::fmt;

use la_puzzles::cases::CaseSet;
use uuid::Uuid;

use crate::events::{DEFAULT_EVENT, get_event};
use crate::stats::{Kind, SessionStats};
use crate::value::{Ms, Penalty, Val};

/// Identificativo di una sessione.
pub type SessionId = Uuid;

/// Lingua dei testi che nascono nel core (nomi predefiniti delle sessioni...).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    It,
    En,
}

/// Nome predefinito: "Sessione 3 (2x2)".
pub fn session_name(number: u64, event: &str, lang: Lang) -> String {
    let short = get_event(event).short_name();
    match lang {
        Lang::It => format!("Sessione {number} ({short})"),
        Lang::En => format!("Session {number} ({short})"),
    }
}

/// Numero di un nome predefinito ("Sessione 3 (2x2)" → 3, anche in inglese e senza il
/// puzzle), altrimenti `None`.
pub fn default_name_number(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("Sessione ").or_else(|| name.strip_prefix("Session "))?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (number, tail) = rest.split_at(digits);
    let tail_ok = tail.is_empty() || (tail.len() >= 3 && tail.starts_with(" (") && tail.ends_with(')'));
    if digits == 0 || !tail_ok || tail.contains('\n') {
        return None;
    }
    number.parse().ok()
}

/// Una solve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solve {
    /// Identificativo unico, generato sul dispositivo: serve alla sincronizzazione.
    pub id: Uuid,
    /// Tempo del timer in millisecondi, senza penalità. Zero in un DNF senza tempo.
    pub raw: Ms,
    pub penalty: Penalty,
    pub scramble: String,
    /// Millisecondi dall'epoca Unix.
    pub date: i64,
    pub comment: String,
    /// Caso dell'Algorithm trainer ("pll_Ua", "oll_27"...), vuoto altrove.
    pub case: String,
    /// Ricostruzione: le mosse della solve.
    pub recon: String,
    /// Come è stata cronometrata.
    pub input: Input,
}

impl Solve {
    /// Solve nuova, con un identificativo nuovo (e origine sconosciuta: la dice chi la crea).
    pub fn new(raw: Ms, penalty: Penalty, scramble: impl Into<String>, date: i64) -> Solve {
        Solve {
            id: Uuid::now_v7(),
            raw,
            penalty,
            scramble: scramble.into(),
            date,
            comment: String::new(),
            case: String::new(),
            recon: String::new(),
            input: Input::Unknown,
        }
    }

    pub fn with_input(mut self, input: Input) -> Solve {
        self.input = input;
        self
    }
}

/// Come è stata cronometrata una solve. Serve a tenere separate, se si vuole, le solve dello
/// Stackmat da quelle fatte sul telefono o con la tastiera (`docs/STATO.md`, "Cambiamento
/// pianificato"). Le solve salvate prima di questo campo, quelle importate e quelle arrivate da
/// un'app che non lo conosce non lo sanno: [`Input::Unknown`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Input {
    #[default]
    Unknown,
    /// Barra spaziatrice (o un altro tasto) sul PC.
    Keyboard,
    Stackmat,
    /// Tocco sullo schermo del telefono.
    Touch,
    /// Tempo scritto a mano, o DNF senza tempo.
    Manual,
}

impl Input {
    /// Il nome usato nei dati salvati (vuoto se sconosciuta).
    pub fn as_str(self) -> &'static str {
        match self {
            Input::Unknown => "",
            Input::Keyboard => "keyboard",
            Input::Stackmat => "stackmat",
            Input::Touch => "touch",
            Input::Manual => "manual",
        }
    }

    /// Dal nome usato nei dati salvati; un nome sconosciuto (di un'app più nuova) vale
    /// [`Input::Unknown`].
    pub fn from_name(name: &str) -> Input {
        match name {
            "keyboard" => Input::Keyboard,
            "stackmat" => Input::Stackmat,
            "touch" => Input::Touch,
            "manual" => Input::Manual,
            _ => Input::Unknown,
        }
    }
}

/// Tipo di sessione. Le sessioni di allenamento non danno record né notifiche e restano
/// fuori dal Profilo, ma contano per streak e attività.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SessionKind {
    #[default]
    Normal,
    Training,
}

impl SessionKind {
    /// Il nome usato nei dati salvati.
    pub fn as_str(self) -> &'static str {
        match self {
            SessionKind::Normal => "normal",
            SessionKind::Training => "training",
        }
    }

    /// Dal nome usato nei dati salvati; `None` per i tipi sconosciuti o tolti.
    pub fn from_name(name: &str) -> Option<SessionKind> {
        match name {
            "normal" => Some(SessionKind::Normal),
            "training" => Some(SessionKind::Training),
            _ => None,
        }
    }
}

/// Cosa si allena in una sessione di Algorithm trainer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Training {
    /// Gruppo di casi: "pll", "oll", "zbll"...
    pub set: String,
    /// Casi scelti.
    pub cases: Vec<String>,
}

/// Una solve con il timer a zero può essere solo DNF: tolto il DNF resterebbe uno 0.00, e
/// un record finto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoTimeToRestore;

impl fmt::Display for NoTimeToRestore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DNF senza tempo: non c'è un tempo da ripristinare")
    }
}

impl std::error::Error for NoTimeToRestore {}

/// Una sessione: le solve di un solo evento, con le statistiche allineate.
#[derive(Clone, Debug)]
pub struct Session {
    pub id: SessionId,
    pub name: String,
    /// Identificativo dell'evento (vedi [`crate::events`]).
    pub event: String,
    /// Creazione, in millisecondi dall'epoca Unix.
    pub created: i64,
    /// Ultimo utilizzo.
    pub used: i64,
    pub kind: SessionKind,
    /// Vuoto nelle sessioni normali.
    pub training: Training,
    /// Vero se la sessione è stata creata sull'app mobile.
    pub mobile: bool,
    solves: Vec<Solve>,
    stats: SessionStats,
}

impl Session {
    /// Sessione normale vuota.
    pub fn new(name: impl Into<String>, event: &str, now: i64, millis: bool) -> Session {
        let scoring = get_event(event).scoring;
        Session {
            id: Uuid::now_v7(),
            name: name.into(),
            event: event.to_owned(),
            created: now,
            used: now,
            kind: SessionKind::Normal,
            training: Training::default(),
            mobile: false,
            solves: Vec::new(),
            stats: SessionStats::new_for(scoring, millis),
        }
    }

    /// La stessa sessione con queste solve al posto delle sue.
    pub fn with_solves(mut self, solves: Vec<Solve>) -> Session {
        let scoring = get_event(&self.event).scoring;
        self.stats = SessionStats::from_columns_for(
            scoring,
            solves.iter().map(|s| s.raw).collect(),
            solves.iter().map(|s| s.penalty).collect(),
            solves.iter().map(|s| s.date).collect(),
            self.stats.millis(),
        );
        self.solves = solves;
        self
    }

    pub fn scoring(&self) -> crate::events::EventScoring {
        self.stats.scoring()
    }

    pub fn is_normal(&self) -> bool {
        self.kind == SessionKind::Normal
    }

    pub fn solves(&self) -> &[Solve] {
        &self.solves
    }

    pub fn stats(&self) -> &SessionStats {
        &self.stats
    }

    /// Valori di una statistica per ogni solve (in cache dalla prima richiesta).
    pub fn series(&mut self, kind: Kind) -> &[Val] {
        self.stats.series(kind)
    }

    /// Centesimi o millesimi.
    pub fn set_millis(&mut self, millis: bool) {
        self.stats.set_millis(millis);
    }

    /// Solve nuova in fondo; la sessione risulta usata alla data della solve.
    pub fn add_solve(&mut self, solve: Solve) {
        self.stats.append(solve.raw, solve.penalty, solve.date);
        self.used = solve.date;
        self.solves.push(solve);
    }

    /// Cambia la penalità della solve `i`. Un DNF senza tempo resta DNF; gli eventi a mosse
    /// (FMC) non ammettono `+2`.
    pub fn set_penalty(&mut self, i: usize, penalty: Penalty) -> Result<(), NoTimeToRestore> {
        if penalty == Penalty::Plus2 && !get_event(&self.event).allows_plus2() {
            return Ok(());
        }
        let solve = &mut self.solves[i];
        if penalty != Penalty::Dnf && solve.raw <= 0 {
            return Err(NoTimeToRestore);
        }
        solve.penalty = penalty;
        self.stats.update(i, solve.raw, penalty);
        Ok(())
    }

    /// Cambia insieme il tempo senza penalità e la penalità della solve `i` (il +2 già compreso
    /// in un tempo scritto a mano). Le regole della penalità sono quelle di [`Session::set_penalty`].
    pub fn set_time(&mut self, i: usize, raw: Ms, penalty: Penalty) -> Result<(), NoTimeToRestore> {
        if penalty == Penalty::Plus2 && !get_event(&self.event).allows_plus2() {
            return Ok(());
        }
        if penalty != Penalty::Dnf && raw <= 0 {
            return Err(NoTimeToRestore);
        }
        self.solves[i].raw = raw;
        self.set_penalty(i, penalty)
    }

    /// Elimina la solve `i` e la restituisce (per poterla rimettere con annulla).
    pub fn delete_solve(&mut self, i: usize) -> Solve {
        self.stats.remove(i);
        self.solves.remove(i)
    }

    /// Rimette una solve eliminata; se nel frattempo la sessione si è accorciata va in fondo.
    /// Restituisce la posizione in cui è finita.
    pub fn insert_solve(&mut self, i: usize, solve: Solve) -> usize {
        let i = i.min(self.solves.len());
        self.stats.insert(i, solve.raw, solve.penalty, solve.date);
        self.solves.insert(i, solve);
        i
    }

    pub fn set_comment(&mut self, i: usize, comment: impl Into<String>) {
        self.solves[i].comment = comment.into();
    }

    pub fn set_recon(&mut self, i: usize, recon: impl Into<String>) {
        self.solves[i].recon = recon.into();
    }

    /// Copia leggera per i calcoli fuori dal thread dell'interfaccia.
    pub fn view(&self) -> SessionView {
        let training = self.kind == SessionKind::Training;
        SessionView {
            id: self.id,
            name: self.name.clone(),
            event: self.event.clone(),
            used: self.used,
            kind: self.kind,
            stats: self.stats.clone(),
            cases: if training { self.solves.iter().map(|s| s.case.clone()).collect() } else { Vec::new() },
            training: training.then(|| self.training.clone()),
        }
    }
}

/// Copia leggera di una sessione per i calcoli di analisi (Profilo, grafico grande): niente
/// testi delle solve, solo le colonne delle statistiche.
#[derive(Clone, Debug)]
pub struct SessionView {
    pub id: SessionId,
    pub name: String,
    pub event: String,
    pub used: i64,
    pub kind: SessionKind,
    pub stats: SessionStats,
    /// Allenamento: il caso di ogni solve.
    pub cases: Vec<String>,
    pub training: Option<Training>,
}

impl SessionView {
    pub fn is_normal(&self) -> bool {
        self.kind == SessionKind::Normal
    }
}

/// Una sessione letta da un altro programma (csTimer), da aggiungere all'elenco.
#[derive(Clone, Debug)]
pub struct ImportedSession {
    /// Nome nel programma di origine; se è solo un numero diventa "Sessione N (cubo)".
    pub name: String,
    pub event: String,
    pub solves: Vec<Solve>,
}

/// L'elenco delle sessioni e quella aperta. Non è mai vuoto.
#[derive(Clone, Debug)]
pub struct Sessions {
    sessions: Vec<Session>,
    current: SessionId,
    lang: Lang,
    millis: bool,
}

impl Sessions {
    /// Elenco dalle sessioni lette; se non ce ne sono nasce "Sessione 1 (3x3)". `current`:
    /// la sessione aperta, se esiste ancora, altrimenti la prima.
    pub fn new(mut sessions: Vec<Session>, current: Option<SessionId>, lang: Lang, millis: bool, now: i64) -> Sessions {
        for s in &mut sessions {
            s.set_millis(millis);
        }
        if sessions.is_empty() {
            sessions.push(Session::new(session_name(1, DEFAULT_EVENT, lang), DEFAULT_EVENT, now, millis));
        }
        let current = current.filter(|id| sessions.iter().any(|s| s.id == *id)).unwrap_or(sessions[0].id);
        Sessions { sessions, current, lang, millis }
    }

    pub fn all(&self) -> &[Session] {
        &self.sessions
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    pub fn millis(&self) -> bool {
        self.millis
    }

    /// Centesimi o millesimi, per tutte le sessioni.
    pub fn set_millis(&mut self, millis: bool) {
        self.millis = millis;
        for s in &mut self.sessions {
            s.set_millis(millis);
        }
    }

    pub fn find(&self, id: SessionId) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn find_mut(&mut self, id: SessionId) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn current_id(&self) -> SessionId {
        self.current
    }

    /// La sessione aperta.
    pub fn current(&self) -> &Session {
        self.find(self.current).unwrap_or(&self.sessions[0])
    }

    pub fn current_mut(&mut self) -> &mut Session {
        let i = self.sessions.iter().position(|s| s.id == self.current).unwrap_or(0);
        &mut self.sessions[i]
    }

    /// Apre una sessione; falso se non esiste.
    pub fn set_current(&mut self, id: SessionId) -> bool {
        let found = self.find(id).is_some();
        if found {
            self.current = id;
        }
        found
    }

    /// `base`, oppure "`base` (2)", "`base` (3)"... se il nome è già preso.
    pub fn unique_name(&self, base: &str) -> String {
        let taken = |name: &str| self.sessions.iter().any(|s| s.name == name);
        if !taken(base) {
            return base.to_owned();
        }
        (2..).map(|k| format!("{base} ({k})")).find(|name| !taken(name)).expect("i numeri non finiscono")
    }

    /// Numero della prossima sessione: uno in più del massimo tra i nomi predefiniti.
    pub fn next_session_number(&self) -> u64 {
        let max = self.sessions.iter().filter_map(|s| default_name_number(&s.name)).max().unwrap_or(0);
        max.saturating_add(1)
    }

    /// "Sessione 3 (2x2)"; per l'allenamento "Algorithm trainer PLL (3x3)".
    pub fn default_name(&self, event: &str, kind: SessionKind, training_set: &str) -> String {
        match kind {
            SessionKind::Training => {
                let short = get_event(event).short_name();
                let set = CaseSet::from_name(training_set).map_or_else(|| training_set.to_uppercase(), |s| s.name().to_owned());
                self.unique_name(&format!("Algorithm trainer {set} ({short})"))
            }
            SessionKind::Normal => self.unique_name(&session_name(self.next_session_number(), event, self.lang)),
        }
    }

    /// Crea una sessione e la apre. Senza nome (o con un nome vuoto) prende quello predefinito.
    pub fn new_session(
        &mut self,
        event: &str,
        name: Option<&str>,
        kind: SessionKind,
        training: Training,
        now: i64,
    ) -> &mut Session {
        self.new_session_with_origin(event, name, kind, training, false, now)
    }

    /// Come [`Self::new_session`], indicando se la sessione nasce sul telefono (`mobile`).
    pub fn new_session_with_origin(
        &mut self,
        event: &str,
        name: Option<&str>,
        kind: SessionKind,
        training: Training,
        mobile: bool,
        now: i64,
    ) -> &mut Session {
        let name = match name.filter(|n| !n.is_empty()) {
            Some(name) => name.to_owned(),
            None => self.default_name(event, kind, &training.set),
        };
        let mut session = Session::new(name, event, now, self.millis);
        session.kind = kind;
        session.training = training;
        session.mobile = mobile;
        self.current = session.id;
        self.sessions.push(session);
        self.sessions.last_mut().expect("appena aggiunta")
    }

    /// Elimina una sessione. Se era l'ultima rimasta ne nasce una vuota; se era quella aperta
    /// si apre l'ultima dell'elenco.
    pub fn delete_session(&mut self, id: SessionId, now: i64) {
        self.sessions.retain(|s| s.id != id);
        if self.sessions.is_empty() {
            let name = session_name(1, DEFAULT_EVENT, self.lang);
            self.sessions.push(Session::new(name, DEFAULT_EVENT, now, self.millis));
        }
        if self.find(self.current).is_none() {
            self.current = self.sessions.last().expect("mai vuoto").id;
        }
    }

    /// Nuovo ordine delle sessioni; quelle non elencate restano in fondo, nel loro ordine.
    pub fn reorder(&mut self, ids: &[SessionId]) {
        let pos = |id: SessionId| ids.iter().position(|&x| x == id).unwrap_or(ids.len());
        self.sessions.sort_by_key(|s| pos(s.id));
    }

    /// La sessione dell'evento (di quel tipo e, per l'allenamento, di quel gruppo di casi)
    /// usata più di recente.
    pub fn session_for_event(&self, event: &str, kind: SessionKind, training_set: Option<&str>) -> Option<&Session> {
        let mut best: Option<&Session> = None;
        for s in &self.sessions {
            let fits = s.event == event && s.kind == kind && training_set.is_none_or(|set| s.training.set == set);
            if fits && best.is_none_or(|b| s.used > b.used) {
                best = Some(s);
            }
        }
        best
    }

    /// Come [`Self::session_for_event`], filtrando per origine (`mobile`: telefono o PC) ed
    /// escludendo opzionalmente una sessione (`exclude`).
    pub fn session_for_event_origin(
        &self,
        event: &str,
        kind: SessionKind,
        training_set: Option<&str>,
        mobile: bool,
        exclude: Option<SessionId>,
    ) -> Option<&Session> {
        let mut best: Option<&Session> = None;
        for s in &self.sessions {
            let fits = s.event == event
                && s.kind == kind
                && s.mobile == mobile
                && exclude != Some(s.id)
                && training_set.is_none_or(|set| s.training.set == set);
            if fits && best.is_none_or(|b| s.used > b.used) {
                best = Some(s);
            }
        }
        best
    }

    /// Segna una sessione (quella aperta, senza `id`) come usata adesso.
    pub fn touch(&mut self, id: Option<SessionId>, now: i64) {
        let id = id.unwrap_or(self.current);
        if let Some(s) = self.find_mut(id) {
            s.used = now;
        }
    }

    /// Aggiunge le sessioni lette da un altro programma; restituisce quante sessioni e quante
    /// solve. Le sessioni senza solve si saltano.
    ///
    /// La sola sessione vuota creata all'avvio viene sostituita: così il suo nome non occupa
    /// "Sessione 1", e si apre la sessione importata usata più di recente (dello stesso evento,
    /// se c'è).
    pub fn add_imported(&mut self, imported: Vec<ImportedSession>) -> (usize, usize) {
        let imported: Vec<ImportedSession> = imported.into_iter().filter(|s| !s.solves.is_empty()).collect();
        let placeholder_event = (self.sessions.len() == 1 && self.sessions[0].solves.is_empty())
            .then(|| self.sessions[0].event.clone());
        if placeholder_event.is_some() && !imported.is_empty() {
            self.sessions.clear();
        }
        let first_new = self.sessions.len();
        let mut solves = 0;
        for source in imported {
            // csTimer numera le sessioni: "3" diventa "Sessione 3 (2x2)"; i nomi scelti
            // dall'utente restano invariati
            let numbered = !source.name.is_empty() && source.name.bytes().all(|b| b.is_ascii_digit());
            let base = match source.name.parse::<u64>() {
                Ok(number) if numbered => session_name(number, &source.event, self.lang),
                _ => source.name,
            };
            let (created, used) = (source.solves[0].date, source.solves[source.solves.len() - 1].date);
            let mut session = Session::new(self.unique_name(&base), &source.event, created, self.millis);
            session.used = used;
            solves += source.solves.len();
            self.sessions.push(session.with_solves(source.solves));
        }
        let added = &self.sessions[first_new..];
        if let (Some(event), false) = (placeholder_event, added.is_empty()) {
            let same: Vec<&Session> = added.iter().filter(|s| s.event == event).collect();
            let pool: Vec<&Session> = if same.is_empty() { added.iter().collect() } else { same };
            let mut latest = pool[0];
            for s in pool {
                if s.used > latest.used {
                    latest = s;
                }
            }
            self.current = latest.id;
        }
        (added.len(), solves)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solve(raw: Ms, date: i64) -> Solve {
        Solve::new(raw, Penalty::Ok, "R U R' U'", date)
    }

    #[test]
    fn le_statistiche_seguono_ogni_modifica() {
        let mut s = Session::new("Prova", "333", 0, false);
        for (i, raw) in [12000, 10000, 15000, 11000, 13000, 9000].into_iter().enumerate() {
            s.add_solve(solve(raw, 1000 + i as i64));
        }
        assert_eq!(s.used, 1005);
        assert_eq!(s.series(Kind::Ao(5)).last(), Some(&Val::time(11330)));
        s.set_penalty(5, Penalty::Plus2).unwrap();
        assert_eq!(s.series(Kind::Ao(5)).last(), Some(&Val::time(11670)));
        let removed = s.delete_solve(1);
        assert_eq!(removed.raw, 10000);
        assert_eq!(s.series(Kind::Ao(5)).last(), Some(&Val::time(12000)));
        assert_eq!(s.insert_solve(99, removed), 5);
        assert_eq!(s.solves().len(), s.stats().len());
        let fresh = s.clone().with_solves(s.solves().to_vec());
        assert_eq!(s.stats().vals(), fresh.stats().vals());
        assert_eq!(s.stats().cached(Kind::Ao(5)), fresh.stats().cached(Kind::Ao(5)));
    }

    #[test]
    fn un_dnf_senza_tempo_resta_dnf() {
        let mut s = Session::new("Prova", "333", 0, false);
        s.add_solve(Solve::new(0, Penalty::Dnf, "", 1));
        assert_eq!(s.set_penalty(0, Penalty::Ok), Err(NoTimeToRestore));
        assert_eq!(s.set_penalty(0, Penalty::Plus2), Err(NoTimeToRestore));
        assert_eq!(s.set_penalty(0, Penalty::Dnf), Ok(()));
        assert_eq!(s.solves()[0].penalty, Penalty::Dnf);
    }

    #[test]
    fn la_vista_porta_i_casi_solo_in_allenamento() {
        let mut s = Session::new("Prova", "333", 0, false);
        let mut one = solve(12000, 1);
        one.case = "pll_Ua".to_owned();
        s.add_solve(one);
        assert!(s.view().cases.is_empty() && s.view().training.is_none());
        s.kind = SessionKind::Training;
        s.training.set = "pll".to_owned();
        let view = s.view();
        assert_eq!(view.cases, ["pll_Ua"]);
        assert_eq!(view.training.as_ref().unwrap().set, "pll");
        assert!(!view.is_normal());
    }

    #[test]
    fn l_elenco_non_resta_mai_vuoto() {
        let mut all = Sessions::new(Vec::new(), None, Lang::It, false, 5);
        assert_eq!(all.current().name, "Sessione 1 (3x3)");
        let first = all.current_id();
        all.delete_session(first, 9);
        assert_eq!(all.all().len(), 1);
        assert_ne!(all.current_id(), first);
        assert_eq!(all.current().created, 9);
        assert!(!all.set_current(first));
    }
}
