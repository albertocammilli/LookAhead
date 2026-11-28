//! Gara: un turno con le regole WCA (`la-core::competition`), fuori dalle sessioni.
//!
//! Il turno ha un evento suo e i suoi scramble (più due di riserva). Ogni tempo fermato dal
//! timer diventa un tentativo da confermare, come con il giudice: la penalità si sceglie lì.
//! Uno scramble sbagliato si cambia prima di partire con una riserva. A turno finito il
//! risultato va nello storico (documenti `round` del database), mai tra le solve.

use la_core::competition::{self as rules, Attempt, Needed, Round};
use la_core::events::{self, CompFormat, Event};
use la_core::model::{Lang, SessionKind};
use la_core::stats::Kind;
use la_core::timefmt::{IntUnit, format_ms, format_solve, parse_manual, parse_time_text, truncate};
use la_core::timer::TimerState;
use la_core::{Ms, Penalty, Val};
use la_scramble::SystemRng;
use la_store::db::Record;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Core, CoreResult, db_err, now_ms};

/// Il tipo dei documenti dei turni nel database.
const ROUND_KIND: &str = "round";

/// Quello che si sceglie prima di cominciare.
#[derive(Clone, Debug, Deserialize)]
pub struct RoundSetup {
    pub event: String,
    /// Cutoff e tempo limite come si scrivono: `1:00`, `45`, vuoto = nessuno.
    pub cutoff: String,
    pub limit: String,
    pub name: String,
    pub round_name: String,
    pub competitor: String,
    pub group: String,
    pub competitor_id: String,
    /// Obiettivo di media (vuoto: il PB di media dell'evento, se c'è).
    pub target: String,
}

/// I valori proposti nella finestra di preparazione.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RoundDefaults {
    pub event: String,
    pub format: &'static str,
    pub cutoff: String,
    pub limit: String,
    pub cutoff_attempts: usize,
    /// Il PB di media dell'evento, come suggerimento per l'obiettivo.
    pub target_hint: String,
    /// Il concorrente da proporre: il nome del profilo.
    pub competitor: String,
}

pub(super) struct ActiveRound {
    event: &'static Event,
    format: CompFormat,
    cutoff: Ms,
    limit: Ms,
    target: Option<Ms>,
    name: String,
    round_name: String,
    competitor: String,
    group: String,
    competitor_id: String,
    scrambles: Vec<String>,
    extras: Vec<String>,
    attempts: Vec<Attempt>,
    /// Riserva che sostituisce lo scramble del tentativo da fare.
    current_extra: Option<usize>,
    extras_used: usize,
    /// Il tempo appena fatto, da confermare.
    pending: Option<Attempt>,
    started: i64,
}

impl ActiveRound {
    pub(super) fn event(&self) -> &'static Event {
        self.event
    }

    fn values(&self) -> Vec<Val> {
        self.attempts.iter().map(Attempt::value).collect()
    }

    fn label(&self) -> String {
        self.current_extra.map_or_else(|| (self.attempts.len() + 1).to_string(), |extra| format!("E{}", extra + 1))
    }

    fn scramble(&self) -> &str {
        match self.current_extra {
            Some(extra) => &self.extras[extra],
            None => self.scrambles.get(self.attempts.len()).map_or("", String::as_str),
        }
    }
}

/// Il tentativo da confermare.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PendingView {
    /// Il risultato con la penalità scelta: `12.34`, `14.34+`, `DNF`.
    pub time: String,
    /// Il tempo del timer (vuoto in un DNF senza tempo).
    pub raw: String,
    pub pen: i64,
    pub over_limit: bool,
}

/// Quello che serve nell'ultimo tentativo per l'obiettivo di media.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct NeededView {
    /// `impossible`, `anything`, `below`.
    pub kind: &'static str,
    pub target: String,
    pub time: String,
}

/// Il turno in corso, per l'interfaccia.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RoundView {
    pub event: String,
    pub event_name: &'static str,
    pub puzzle: &'static str,
    pub format: &'static str,
    pub name: String,
    pub round_name: String,
    /// Il tentativo da fare: `3`, oppure `E1` con una riserva.
    pub label: String,
    pub total: usize,
    pub cutoff: String,
    pub limit: String,
    /// I risultati dei tentativi fatti.
    pub results: Vec<String>,
    pub scramble: String,
    pub extras_left: usize,
    /// Migliore e peggiore media possibile: solo prima dell'ultimo tentativo della media di 5.
    pub bpa: String,
    pub wpa: String,
    pub needed: Option<NeededView>,
    pub pending: Option<PendingView>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AttemptView {
    /// `1`...`5`, con la riserva usata: `3 (E1)`.
    pub label: String,
    pub result: String,
    pub scramble: String,
    /// Escluso dalla media (il migliore e il peggiore della media di 5).
    pub trimmed: bool,
}

/// Un turno giocato: il risultato e il foglio.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RoundSummary {
    pub id: String,
    pub date: i64,
    pub event: String,
    pub event_name: &'static str,
    pub format: &'static str,
    pub total: usize,
    pub name: String,
    pub round_name: String,
    pub competitor: String,
    pub group: String,
    pub competitor_id: String,
    pub cutoff: String,
    pub limit: String,
    pub attempts: Vec<AttemptView>,
    pub best: String,
    /// La media; `-` se non si può calcolare.
    pub average: String,
    pub made_cutoff: bool,
    /// Riga da copiare: "3x3 media 12.34: 12.50 (11.02) 13.01 (14.22) 11.51".
    pub line: String,
}

/// `1:00`, `90`, `10:00` → millisecondi (vuoto = 0, nessun limite); `None` se non si legge.
pub fn parse_limit(text: &str) -> Option<Ms> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    // un numero senza separatori sono secondi: "90" = un minuto e mezzo
    let with_point = if text.contains(['.', ',', ':']) { text.to_owned() } else { format!("{text}.") };
    parse_time_text(&with_point, IntUnit::Centis).filter(|&ms| ms > 0)
}

/// Un cutoff o un tempo limite come si scrive: `1:00`, `45`; vuoto se non c'è.
pub fn limit_text(ms: Ms, sep: &str) -> String {
    if ms == 0 {
        return String::new();
    }
    let text = rules::format_result(Val::time(ms), sep);
    text.strip_suffix(&format!("{sep}00")).map_or(text.clone(), str::to_owned)
}

fn round_json(round: &Round) -> Value {
    json!({
        "date": round.date,
        "event": round.event,
        "fmt": round.format.as_str(),
        "name": round.name,
        "round_name": round.round_name,
        "competitor": round.competitor,
        "cutoff": round.cutoff,
        "limit": round.limit,
        "group": round.group,
        "competitor_id": round.competitor_id,
        "attempts": round.attempts.iter().map(|a| json!({
            "raw": a.raw, "penalty": a.penalty.code(), "scramble": a.scramble, "date": a.date, "extra": a.extra, "limit": a.limit,
        })).collect::<Vec<_>>(),
    })
}

fn round_from_json(id: Uuid, data: &Value) -> Option<Round> {
    let text = |key: &str| data.get(key).and_then(Value::as_str).map(str::to_owned);
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_i64);
    let attempts = data
        .get("attempts")?
        .as_array()?
        .iter()
        .map(|a| {
            Some(Attempt {
                raw: number(a, "raw")?,
                penalty: Penalty::from_code(number(a, "penalty")?),
                scramble: a.get("scramble")?.as_str()?.to_owned(),
                date: number(a, "date")?,
                extra: a.get("extra").and_then(Value::as_str).unwrap_or_default().to_owned(),
                limit: number(a, "limit")?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Round {
        id,
        date: number(data, "date")?,
        event: text("event")?,
        format: CompFormat::from_name(&text("fmt")?)?,
        name: text("name")?,
        round_name: text("round_name")?,
        competitor: text("competitor")?,
        cutoff: number(data, "cutoff")?,
        limit: number(data, "limit")?,
        attempts,
        group: text("group").unwrap_or_default(),
        competitor_id: text("competitor_id").unwrap_or_default(),
    })
}

impl Core {
    fn summary_of(&self, round: &Round) -> RoundSummary {
        let sep = self.sep();
        let event = events::get_event(&round.event);
        let values = round.values();
        let result = rules::round_result(round.format, &values, round.cutoff);
        // nella media di 5 completa il migliore e il peggiore non contano
        let mut order: Vec<usize> = (0..values.len()).collect();
        order.sort_by_key(|&i| (values[i], i));
        let trimmed = |i: usize| round.format == CompFormat::Ao5 && values.len() == 5 && (i == order[0] || i == order[4]);
        RoundSummary {
            id: round.id.to_string(),
            date: round.date,
            event: round.event.clone(),
            event_name: event.name,
            format: round.format.as_str(),
            total: round.format.attempts(),
            name: round.name.clone(),
            round_name: round.round_name.clone(),
            competitor: round.competitor.clone(),
            group: round.group.clone(),
            competitor_id: round.competitor_id.clone(),
            cutoff: limit_text(round.cutoff, sep),
            limit: limit_text(round.limit, sep),
            attempts: round
                .attempts
                .iter()
                .enumerate()
                .map(|(i, a)| AttemptView {
                    label: if a.extra.is_empty() { (i + 1).to_string() } else { format!("{} ({})", i + 1, a.extra) },
                    result: rules::format_result(a.value(), sep),
                    scramble: a.scramble.clone(),
                    trimmed: trimmed(i),
                })
                .collect(),
            best: rules::format_result(result.best, sep),
            average: result.average.map_or_else(|| "-".to_owned(), |v| rules::format_result(v, sep)),
            made_cutoff: result.made_cutoff,
            line: rules::result_line(event.name, round.format, &round.attempts, round.cutoff, sep, self.settings.lang()),
        }
    }

    /// Cutoff e tempo limite da proporre per un evento: gli ultimi usati, o quelli tipici.
    pub fn round_defaults(&self, event: &str) -> CoreResult<RoundDefaults> {
        let event = events::find_event(event).ok_or_else(|| "evento sconosciuto".to_owned())?;
        let saved = self.db.meta(&format!("limits_{}", event.id)).map_err(db_err)?.and_then(|text| {
            let (cutoff, limit) = text.split_once(',')?;
            Some((cutoff.parse().ok()?, limit.parse().ok()?))
        });
        let (cutoff, limit) = rules::limits_for(saved, event.id);
        let format = event.comp_format();
        let avg_kind = if format == CompFormat::Mo3 { Kind::Mo(3) } else { Kind::Ao(5) };
        // il PB di media dell'evento, tra le sessioni normali
        let best_average = self
            .sessions
            .all()
            .iter()
            .filter(|s| s.event == event.id && s.kind == SessionKind::Normal)
            .filter_map(|s| s.stats().series_or_compute(avg_kind).iter().filter_map(|v| v.ms()).min())
            .min();
        Ok(RoundDefaults {
            event: event.id.to_owned(),
            format: format.as_str(),
            cutoff: limit_text(cutoff, self.sep()),
            limit: limit_text(limit, self.sep()),
            cutoff_attempts: format.cutoff_attempts(),
            target_hint: best_average.map(|ms| format_ms(truncate(ms, false), false, self.sep(), false)).unwrap_or_default(),
            competitor: self.profile_texts()?.0,
        })
    }

    /// Comincia un turno: prepara gli scramble (con due di riserva) e le regole del timer.
    pub fn start_round(&mut self, setup: &RoundSetup) -> CoreResult<RoundView> {
        self.idle()?;
        let event = events::find_event(&setup.event).ok_or_else(|| "evento sconosciuto".to_owned())?;
        let bad_time = || self.tr("Tempo non valido (es. 1:00, 45, 10:00).", "Invalid time (e.g. 1:00, 45, 10:00).").to_owned();
        let cutoff = parse_limit(&setup.cutoff).ok_or_else(bad_time)?;
        let limit = parse_limit(&setup.limit).ok_or_else(bad_time)?;
        let target = parse_limit(&setup.target).ok_or_else(bad_time)?;
        if cutoff != 0 && limit != 0 && cutoff > limit {
            return Err(self.tr("Il cutoff non può superare il tempo limite.", "The cutoff cannot be above the time limit.").to_owned());
        }
        let format = event.comp_format();
        let hint = self.round_defaults(event.id)?.target_hint;
        let target = if target > 0 { Some(target) } else { parse_limit(&hint).filter(|&ms| ms > 0) };
        let mut rng = SystemRng::new();
        let mut scrambles = Vec::new();
        for _ in 0..format.attempts() + rules::EXTRAS {
            scrambles.push(la_scramble::generate(event.scrambler, &mut rng).map_err(|e| e.to_string())?);
        }
        let extras = scrambles.split_off(format.attempts());
        let or = |text: &str, it: &str, en: &str| if text.trim().is_empty() { self.tr(it, en).to_owned() } else { text.trim().to_owned() };
        self.round = Some(ActiveRound {
            event,
            format,
            cutoff,
            limit,
            target,
            name: or(&setup.name, "Gara", "Competition"),
            round_name: or(&setup.round_name, "Primo turno", "First round"),
            competitor: setup.competitor.trim().to_owned(),
            group: setup.group.trim().to_owned(),
            competitor_id: setup.competitor_id.trim().to_owned(),
            scrambles,
            extras,
            attempts: Vec::new(),
            current_extra: None,
            extras_used: 0,
            pending: None,
            started: now_ms(),
        });
        self.db.set_meta(&format!("limits_{}", event.id), &format!("{cutoff},{limit}")).map_err(db_err)?;
        // in gara l'ispezione è obbligatoria, tranne che per i blindfolded
        self.configure_timer();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(self.round_view().expect("il turno è appena cominciato"))
    }

    /// Il turno in corso; `None` fuori dalla gara.
    pub fn round_view(&self) -> Option<RoundView> {
        let round = self.round.as_ref()?;
        let (millis, sep) = (self.millis(), self.sep());
        let values = round.values();
        let last_of_five = round.format == CompFormat::Ao5 && values.len() == 4;
        let (bpa, wpa) = if last_of_five {
            let (bpa, wpa) = rules::bpa_wpa(&values);
            (rules::format_result(bpa, sep), rules::format_result(wpa, sep))
        } else {
            (String::new(), String::new())
        };
        let needed = round.target.filter(|_| last_of_five).map(|target| {
            let (kind, time) = match rules::needed_for(&values, target) {
                Needed::Impossible => ("impossible", String::new()),
                Needed::Anything => ("anything", String::new()),
                Needed::Below(ms) => ("below", format_ms(truncate(ms, false), false, sep, false)),
            };
            NeededView { kind, target: format_ms(truncate(target, false), false, sep, false), time }
        });
        Some(RoundView {
            event: round.event.id.to_owned(),
            event_name: round.event.name,
            puzzle: round.event.puzzle,
            format: round.format.as_str(),
            name: round.name.clone(),
            round_name: round.round_name.clone(),
            label: round.label(),
            total: round.format.attempts(),
            cutoff: limit_text(round.cutoff, sep),
            limit: limit_text(round.limit, sep),
            results: values.iter().map(|&v| rules::format_result(v, sep)).collect(),
            scramble: round.scramble().to_owned(),
            extras_left: round.extras.len() - round.extras_used,
            bpa,
            wpa,
            needed,
            pending: round.pending.as_ref().map(|a| PendingView {
                time: if a.over_limit() { "DNF".to_owned() } else { format_solve(a.raw, a.penalty, millis, sep) },
                raw: if a.raw > 0 { format_ms(truncate(a.raw, millis), millis, sep, false) } else { String::new() },
                pen: a.penalty.code(),
                over_limit: a.over_limit(),
            }),
        })
    }

    /// Il tempo appena fatto diventa il tentativo da confermare.
    pub(super) fn round_attempt(&mut self, raw: Ms, penalty: Penalty) {
        if let Some(round) = self.round.as_mut() {
            let extra = round.current_extra.map(|e| format!("E{}", e + 1)).unwrap_or_default();
            // il tentativo conosce il tempo limite: con un +2 dato dal giudice può diventare DNF
            round.pending = Some(Attempt { raw, penalty, scramble: round.scramble().to_owned(), date: now_ms(), extra, limit: round.limit });
        }
    }

    /// Tempo scritto a mano durante il turno.
    pub fn round_manual(&mut self, text: &str) -> CoreResult<RoundView> {
        self.idle()?;
        self.round_free()?;
        let (raw, penalty) = parse_manual(text, IntUnit::Centis).ok_or_else(|| "tempo non valido".to_owned())?;
        let inspection = std::mem::take(&mut self.manual_penalty);
        let penalty = match (penalty, inspection) {
            (Penalty::Dnf, _) | (_, Penalty::Dnf) => Penalty::Dnf,
            (Penalty::Plus2, _) | (_, Penalty::Plus2) => Penalty::Plus2,
            _ => Penalty::Ok,
        };
        self.round_attempt(raw, penalty);
        Ok(self.round_view().expect("turno in corso"))
    }

    /// DNF senza tempo durante il turno.
    pub fn round_dnf(&mut self) -> CoreResult<RoundView> {
        self.idle()?;
        self.round_free()?;
        self.round_attempt(0, Penalty::Dnf);
        Ok(self.round_view().expect("turno in corso"))
    }

    /// Il turno c'è e non aspetta la conferma di un tentativo.
    fn round_free(&self) -> CoreResult<()> {
        match &self.round {
            Some(round) if round.pending.is_none() => Ok(()),
            Some(_) => Err(self.tr("Conferma prima il tentativo", "Confirm the attempt first").to_owned()),
            None => Err(self.tr("Nessuna gara in corso", "No competition running").to_owned()),
        }
    }

    /// Cambia la penalità del tentativo da confermare. Un tentativo senza tempo resta DNF.
    pub fn round_penalty(&mut self, code: i64) -> CoreResult<RoundView> {
        let pending = self.round.as_mut().and_then(|r| r.pending.as_mut()).ok_or("nessun tentativo da confermare")?;
        if pending.raw > 0 {
            pending.penalty = Penalty::from_code(code);
        }
        Ok(self.round_view().expect("turno in corso"))
    }

    /// Conferma il tentativo. A turno finito il risultato va nello storico e torna il foglio.
    pub fn round_confirm(&mut self) -> CoreResult<(Option<RoundView>, Option<RoundSummary>)> {
        let round = self.round.as_mut().ok_or("nessuna gara in corso")?;
        let attempt = round.pending.take().ok_or("nessun tentativo da confermare")?;
        round.attempts.push(attempt);
        round.current_extra = None;
        if !rules::round_finished(round.format, &round.values(), round.cutoff) {
            self.refresh_idle_text();
            self.timer.take_events();
            return Ok((self.round_view(), None));
        }
        let round = self.round.take().expect("turno in corso");
        let played = Round {
            id: Uuid::now_v7(),
            date: round.started,
            event: round.event.id.to_owned(),
            format: round.format,
            name: round.name,
            round_name: round.round_name,
            competitor: round.competitor,
            cutoff: round.cutoff,
            limit: round.limit,
            attempts: round.attempts,
            group: round.group,
            competitor_id: round.competitor_id,
        };
        self.db.save_record(ROUND_KIND, &Record { id: played.id, data: round_json(&played) }, now_ms()).map_err(db_err)?;
        self.configure_timer();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok((None, Some(self.summary_of(&played))))
    }

    /// Scramble sbagliato: il tentativo si fa con il prossimo scramble di riserva.
    pub fn round_extra(&mut self) -> CoreResult<RoundView> {
        self.idle()?;
        self.round_free()?;
        let no_extras = self.tr("Riserve finite", "No extra scrambles left").to_owned();
        let round = self.round.as_mut().expect("turno in corso");
        if round.extras_used >= round.extras.len() {
            return Err(no_extras);
        }
        round.current_extra = Some(round.extras_used);
        round.extras_used += 1;
        Ok(self.round_view().expect("turno in corso"))
    }

    /// Abbandona il turno: non resta niente nello storico.
    pub fn cancel_round(&mut self) -> CoreResult<()> {
        if self.timer.state() != TimerState::Idle {
            self.timer.cancel();
        }
        self.idle()?;
        self.round = None;
        self.configure_timer();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(())
    }

    /// Il testo del tempo a riposo durante il turno: l'ultimo risultato, o lo zero.
    pub(super) fn round_idle_text(&self) -> Option<String> {
        let round = self.round.as_ref()?;
        Some(match round.attempts.last() {
            Some(a) => rules::format_result(a.value(), self.sep()),
            None => format_ms(0, self.millis(), self.sep(), false),
        })
    }

    fn rounds(&self) -> CoreResult<Vec<Round>> {
        let mut rounds: Vec<Round> = self.db.records(ROUND_KIND).map_err(db_err)?.iter().filter_map(|r| round_from_json(r.id, &r.data)).collect();
        rounds.sort_by_key(|r| std::cmp::Reverse(r.date));
        Ok(rounds)
    }

    /// Le gare giocate, dalla più recente.
    pub fn round_history(&self) -> CoreResult<Vec<RoundSummary>> {
        Ok(self.rounds()?.iter().map(|r| self.summary_of(r)).collect())
    }

    pub fn delete_round(&mut self, id: &str) -> CoreResult<Vec<RoundSummary>> {
        let id = Uuid::parse_str(id).map_err(|_| "gara sconosciuta".to_owned())?;
        self.db.delete_record(ROUND_KIND, id, now_ms()).map_err(db_err)?;
        self.round_history()
    }

    /// Mette nello storico i turni letti dai dati dell'app Python (quelli già presenti, stesso
    /// identificativo, si riscrivono uguali).
    pub(super) fn import_rounds(&mut self, rounds: &[Round]) -> CoreResult<usize> {
        let now = now_ms();
        for round in rounds {
            self.db.save_record(ROUND_KIND, &Record { id: round.id, data: round_json(round) }, now).map_err(db_err)?;
        }
        Ok(rounds.len())
    }

    /// La lingua dei testi che nascono qui.
    #[allow(dead_code)]
    fn italian(&self) -> bool {
        self.settings.lang() == Lang::It
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiti_scritti_e_letti() {
        assert_eq!(parse_limit(""), Some(0));
        assert_eq!(parse_limit("  "), Some(0));
        assert_eq!(parse_limit("90"), Some(90_000));
        assert_eq!(parse_limit("1:00"), Some(60_000));
        assert_eq!(parse_limit("10:00"), Some(600_000));
        assert_eq!(parse_limit("45.5"), Some(45_500));
        assert_eq!(parse_limit("boh"), None);
        assert_eq!(parse_limit("0"), None);
        assert_eq!(limit_text(0, "."), "");
        assert_eq!(limit_text(60_000, "."), "1:00");
        assert_eq!(limit_text(45_000, "."), "45");
        assert_eq!(limit_text(45_500, ","), "45,50");
        assert_eq!(limit_text(600_000, "."), "10:00");
    }

    #[test]
    fn turno_scritto_e_riletto() {
        let round = Round {
            id: Uuid::now_v7(),
            date: 1_700_000_000_000,
            event: "333".to_owned(),
            format: CompFormat::Ao5,
            name: "Gara di casa".to_owned(),
            round_name: "Finale".to_owned(),
            competitor: "Chi gareggia".to_owned(),
            cutoff: 0,
            limit: 600_000,
            attempts: vec![Attempt { raw: 12_345, penalty: Penalty::Plus2, scramble: "R U".to_owned(), date: 1_700_000_001_000, extra: "E1".to_owned(), limit: 600_000 }],
            group: "A".to_owned(),
            competitor_id: "7".to_owned(),
        };
        assert_eq!(round_from_json(round.id, &round_json(&round)), Some(round));
        assert_eq!(round_from_json(Uuid::nil(), &json!({"date": 1})), None);
    }
}
