//! Modalità gara: formato WCA, cutoff, tempo limite, migliore e peggiore media possibile.
//!
//! Formato (regolamento 9b): media di 5 per tutti gli eventi, migliore di 3 per i blindfolded.
//! Media: si tolgono il migliore e il peggiore (un DNF è il peggiore; con due DNF la media è
//! DNF) e si arrotonda al centesimo; i singoli sono troncati al centesimo; oltre i 10 minuti
//! singoli e medie si arrotondano al secondo (9f1, 9f2). Turno combinato (9g): senza un
//! risultato sotto il cutoff nei primi 2 tentativi (1 per il migliore di 3) il turno finisce
//! lì. Oltre il tempo limite il tentativo è DNF (A1a4): conta il risultato con le penalità,
//! quindi anche un +2 può farlo superare.

use uuid::Uuid;

use crate::events::CompFormat;
use crate::model::Lang;
use crate::timefmt::format_ms;
use crate::value::{Ms, PLUS2_MS, Penalty, Val};

/// Scramble di riserva per turno (E1, E2).
pub const EXTRAS: usize = 2;
/// Da qui in su i risultati si arrotondano al secondo.
pub const TEN_MINUTES: Ms = 600_000;

impl CompFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            CompFormat::Ao5 => "ao5",
            CompFormat::Mo3 => "mo3",
            CompFormat::Bo3 => "bo3",
        }
    }

    pub fn from_name(name: &str) -> Option<CompFormat> {
        match name {
            "ao5" => Some(CompFormat::Ao5),
            "mo3" => Some(CompFormat::Mo3),
            "bo3" => Some(CompFormat::Bo3),
            _ => None,
        }
    }

    /// Tentativi di un turno.
    pub fn attempts(self) -> usize {
        match self {
            CompFormat::Ao5 => 5,
            CompFormat::Mo3 | CompFormat::Bo3 => 3,
        }
    }

    /// Tentativi entro cui serve un risultato sotto il cutoff.
    pub fn cutoff_attempts(self) -> usize {
        match self {
            CompFormat::Ao5 => 2,
            CompFormat::Mo3 | CompFormat::Bo3 => 1,
        }
    }
}

/// Cutoff e tempo limite tipici delle gare (millisecondi; cutoff 0 = nessuno), proposti la
/// prima volta per ogni evento.
pub fn typical_limits(event: &str) -> (Ms, Ms) {
    match event {
        "222" => (0, 60_000),
        "444" => (150_000, 240_000),
        "555" => (180_000, 300_000),
        "666" => (300_000, 480_000),
        "777" => (420_000, 600_000),
        "333fm" => (0, 3_600_000),
        "333oh" | "sq1" | "fto" => (60_000, 120_000),
        "clock" | "pyram" | "skewb" => (30_000, 60_000),
        "minx" => (180_000, 300_000),
        _ => (0, 600_000),
    }
}

/// Cutoff e tempo limite da proporre: gli ultimi usati per l'evento, o quelli tipici.
pub fn limits_for(saved: Option<(Ms, Ms)>, event: &str) -> (Ms, Ms) {
    saved.filter(|&(cutoff, limit)| cutoff >= 0 && limit >= 0).unwrap_or_else(|| typical_limits(event))
}

/// Un tentativo di gara.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    /// Tempo del timer in millisecondi.
    pub raw: Ms,
    pub penalty: Penalty,
    pub scramble: String,
    /// Millisecondi dall'epoca Unix.
    pub date: i64,
    /// "E1" o "E2" se ha sostituito uno scramble sbagliato.
    pub extra: String,
    /// Tempo limite del turno (0 = nessuno).
    pub limit: Ms,
}

impl Attempt {
    /// Tempo troncato al centesimo, con il +2 (senza guardare DNF e tempo limite).
    fn timed(&self) -> Ms {
        self.raw.div_euclid(10) * 10 + if self.penalty == Penalty::Plus2 { PLUS2_MS } else { 0 }
    }

    /// DNF perché il risultato, penalità comprese, arriva al tempo limite.
    pub fn over_limit(&self) -> bool {
        self.limit != 0 && self.timed() >= self.limit
    }

    /// Il risultato del tentativo come lo scrive la WCA.
    pub fn value(&self) -> Val {
        if self.penalty == Penalty::Dnf || self.over_limit() {
            return Val::DNF;
        }
        let v = self.timed();
        Val::time(if v >= TEN_MINUTES { (v + 500).div_euclid(1000) * 1000 } else { v })
    }
}

/// Media di `count` risultati di somma `sum`, arrotondata al centesimo o, da 10 minuti, al secondo.
fn rounded(sum: Ms, count: i64) -> Val {
    let unit = if sum >= TEN_MINUTES * count { 1000 } else { 10 };
    Val::time((2 * sum + unit * count).div_euclid(2 * unit * count) * unit)
}

/// Media di 5 della WCA: senza il migliore e il peggiore.
pub fn wca_average(values: &[Val]) -> Val {
    let mut sorted = values.to_vec();
    sorted.sort();
    let mid = &sorted[1..sorted.len() - 1];
    let mut sum = 0;
    for v in mid {
        match v.ms() {
            Some(ms) => sum += ms,
            None => return Val::DNF,
        }
    }
    rounded(sum, 3)
}

/// Media semplice (mo3 dei blindfolded): DNF se c'è un DNF.
pub fn wca_mean(values: &[Val]) -> Val {
    let mut sum = 0;
    for v in values {
        match v.ms() {
            Some(ms) => sum += ms,
            None => return Val::DNF,
        }
    }
    rounded(sum, values.len() as i64)
}

/// Vero se uno dei primi tentativi è sotto il cutoff, falso se non lo è nessuno, `None` se non
/// si sa ancora. Senza cutoff è sempre vero.
pub fn cutoff_passed(format: CompFormat, values: &[Val], cutoff: Ms) -> Option<bool> {
    if cutoff == 0 {
        return Some(true);
    }
    let k = format.cutoff_attempts();
    if values.iter().take(k).any(|v| v.ms().is_some_and(|ms| ms < cutoff)) {
        return Some(true);
    }
    (values.len() >= k).then_some(false)
}

/// Il turno è finito: tutti i tentativi fatti, oppure fermato dal cutoff.
pub fn round_finished(format: CompFormat, values: &[Val], cutoff: Ms) -> bool {
    values.len() >= format.attempts() || cutoff_passed(format, values, cutoff) == Some(false)
}

/// Il risultato di un turno.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundResult {
    /// Il migliore (niente senza tentativi).
    pub best: Val,
    /// La media; `None` se non si può calcolare (turno incompleto o fermato dal cutoff).
    pub average: Option<Val>,
    pub made_cutoff: bool,
}

/// Migliore e media di un turno.
pub fn round_result(format: CompFormat, values: &[Val], cutoff: Ms) -> RoundResult {
    let best = values.iter().copied().min().unwrap_or(Val::NONE);
    let complete = values.len() == format.attempts();
    match format {
        CompFormat::Bo3 => RoundResult { best, average: complete.then(|| wca_mean(values)), made_cutoff: true },
        CompFormat::Mo3 => {
            let made_cutoff = cutoff_passed(format, values, cutoff) != Some(false);
            RoundResult { best, average: (complete && made_cutoff).then(|| wca_mean(values)), made_cutoff }
        }
        CompFormat::Ao5 => {
            let made_cutoff = cutoff_passed(format, values, cutoff) != Some(false);
            RoundResult { best, average: (complete && made_cutoff).then(|| wca_average(values)), made_cutoff }
        }
    }
}

/// Migliore e peggiore media possibile dopo 4 tentativi della media di 5.
pub fn bpa_wpa(values: &[Val]) -> (Val, Val) {
    let with = |last: Val| {
        let mut all = values.to_vec();
        all.push(last);
        wca_average(&all)
    };
    (with(Val::time(0)), with(Val::DNF))
}

/// Che cosa serve nell'ultimo tentativo per una media sotto un tempo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needed {
    /// Non si può più.
    Impossible,
    /// Va bene qualsiasi risultato.
    Anything,
    /// Serve un tempo sotto questo.
    Below(Ms),
}

/// Tempo da battere nell'ultimo tentativo per una media sotto `target`.
pub fn needed_for(values: &[Val], target: Ms) -> Needed {
    let (bpa, wpa) = bpa_wpa(values);
    if bpa.ms().is_none_or(|b| b >= target) {
        return Needed::Impossible;
    }
    if wpa.ms().is_some_and(|w| w < target) {
        return Needed::Anything;
    }
    let mut sorted = values.to_vec();
    sorted.sort();
    match (sorted[1].ms(), sorted[2].ms()) {
        (Some(a), Some(b)) => Needed::Below(3 * target - a - b),
        _ => Needed::Impossible,
    }
}

/// Risultato di gara: `12.34`, `1:05.21`, `10:32` (da 10 minuti senza decimali), `DNF`, `-`.
pub fn format_result(v: Val, sep: &str) -> String {
    match v.ms() {
        None if v.is_dnf() => "DNF".to_owned(),
        None => "-".to_owned(),
        Some(ms) if ms >= TEN_MINUTES => {
            let text = format_ms(ms, false, sep, false);
            text.rsplit_once(sep).map_or(text.clone(), |(whole, _)| whole.to_owned())
        }
        Some(ms) => format_ms(ms, false, sep, false),
    }
}

/// Riga da copiare: "3x3 media 12.34: 12.50 (11.02) 13.01 (14.22) 11.51".
pub fn result_line(event_name: &str, format: CompFormat, attempts: &[Attempt], cutoff: Ms, sep: &str, lang: Lang) -> String {
    let values: Vec<Val> = attempts.iter().map(Attempt::value).collect();
    let result = round_result(format, &values, cutoff);
    let mut shown: Vec<String> = values.iter().map(|&v| format_result(v, sep)).collect();
    if format == CompFormat::Ao5 && values.len() == 5 {
        let mut order: Vec<usize> = (0..5).collect();
        order.sort_by_key(|&i| (values[i], i));
        for i in [order[0], order[4]] {
            shown[i] = format!("({})", shown[i]);
        }
    }
    let head = match (result.average.filter(|_| format != CompFormat::Bo3), format, lang) {
        (Some(average), CompFormat::Mo3, Lang::It) => format!("{event_name} media {}", format_result(average, sep)),
        (Some(average), CompFormat::Mo3, Lang::En) => format!("{event_name} mean {}", format_result(average, sep)),
        (Some(average), _, Lang::It) => format!("{event_name} media {}", format_result(average, sep)),
        (Some(average), _, Lang::En) => format!("{event_name} average {}", format_result(average, sep)),
        (None, _, Lang::It) => format!("{event_name} migliore {}", format_result(result.best, sep)),
        (None, _, Lang::En) => format!("{event_name} best {}", format_result(result.best, sep)),
    };
    format!("{head}: {}", shown.join(" "))
}

/// Un turno di gara giocato.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub id: Uuid,
    /// Millisecondi dall'epoca Unix.
    pub date: i64,
    pub event: String,
    pub format: CompFormat,
    /// Nome della gara.
    pub name: String,
    /// Nome del turno.
    pub round_name: String,
    pub competitor: String,
    pub cutoff: Ms,
    pub limit: Ms,
    pub attempts: Vec<Attempt>,
    pub group: String,
    pub competitor_id: String,
}

impl Round {
    /// I risultati dei tentativi.
    pub fn values(&self) -> Vec<Val> {
        self.attempts.iter().map(Attempt::value).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(ms: &[i64]) -> Vec<Val> {
        ms.iter().map(|&x| if x < 0 { Val::DNF } else { Val::time(x) }).collect()
    }

    #[test]
    fn media_di_cinque() {
        assert_eq!(wca_average(&times(&[12500, 11020, 13010, 14220, 11510])), Val::time(12340));
        assert_eq!(wca_average(&times(&[12500, -1, 13010, 14220, 11510])), Val::time(13240));
        assert_eq!(wca_average(&times(&[12500, -1, 13010, -1, 11510])), Val::DNF);
        // oltre i dieci minuti si arrotonda al secondo
        assert_eq!(wca_average(&times(&[600_000, 601_000, 602_000, 603_500, 590_000])), Val::time(601_000));
    }

    #[test]
    fn il_tempo_limite_vale_con_il_più_due() {
        let mut a = Attempt { raw: 58_500, penalty: Penalty::Ok, scramble: String::new(), date: 0, extra: String::new(), limit: 60_000 };
        assert_eq!(a.value(), Val::time(58_500));
        a.penalty = Penalty::Plus2;
        assert!(a.over_limit());
        assert_eq!(a.value(), Val::DNF);
        a.limit = 0;
        assert_eq!(a.value(), Val::time(60_500));
    }

    #[test]
    fn limiti_proposti() {
        assert_eq!(limits_for(None, "444"), (150_000, 240_000));
        assert_eq!(limits_for(None, "555"), (180_000, 300_000));
        assert_eq!(limits_for(None, "666"), (300_000, 480_000));
        assert_eq!(limits_for(None, "777"), (420_000, 600_000));
        assert_eq!(limits_for(None, "fto"), (60_000, 120_000));
        assert_eq!(limits_for(Some((20_000, 40_000)), "444"), (20_000, 40_000));
        assert_eq!(limits_for(Some((-1, 40_000)), "non esiste"), (0, 600_000));
    }

    #[test]
    fn media_di_tre_in_gara() {
        assert_eq!(CompFormat::Mo3.attempts(), 3);
        assert_eq!(CompFormat::Mo3.cutoff_attempts(), 1);
        assert_eq!(CompFormat::from_name("mo3"), Some(CompFormat::Mo3));
        // cutoff non passato al primo tentativo -> turno finito, niente media
        let missed = round_result(CompFormat::Mo3, &times(&[310_000]), 300_000);
        assert!(!missed.made_cutoff && missed.average.is_none());
        assert!(round_finished(CompFormat::Mo3, &times(&[310_000]), 300_000));
        // turno completo di 3 tentativi -> media semplice
        let atts: Vec<Attempt> = [180_000, 190_000, 200_000]
            .into_iter()
            .map(|raw| Attempt { raw, penalty: Penalty::Ok, scramble: String::new(), date: 0, extra: String::new(), limit: 0 })
            .collect();
        let vals: Vec<Val> = atts.iter().map(Attempt::value).collect();
        let res = round_result(CompFormat::Mo3, &vals, 300_000);
        assert!(res.made_cutoff && res.best == Val::time(180_000) && res.average == Some(Val::time(190_000)));
        assert_eq!(result_line("6x6", CompFormat::Mo3, &atts, 300_000, ".", Lang::It), "6x6 media 3:10.00: 3:00.00 3:10.00 3:20.00");
        assert_eq!(result_line("6x6", CompFormat::Mo3, &atts, 300_000, ".", Lang::En), "6x6 mean 3:10.00: 3:00.00 3:10.00 3:20.00");
    }
}
