//! Giorni di calendario e istanti: il fuso orario arriva sempre da fuori, così i calcoli
//! restano ripetibili (l'app passa quello del dispositivo, i test uno fisso).

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone};

/// L'istante (millisecondi dall'epoca Unix) di una data e ora locali.
///
/// Se l'ora si ripete (fine dell'ora legale) vale la prima; se non esiste (l'orologio salta in
/// avanti) vale il primo istante che esiste dopo.
pub fn local_ms<Tz: TimeZone>(tz: &Tz, local: NaiveDateTime) -> i64 {
    (0..=8)
        .find_map(|half_hours| tz.from_local_datetime(&(local + Duration::minutes(30 * half_hours))).earliest())
        .map_or_else(|| local.and_utc().timestamp_millis(), |t| t.timestamp_millis())
}

/// La mezzanotte locale con cui comincia `date`, in millisecondi dall'epoca Unix.
pub fn midnight_ms<Tz: TimeZone>(tz: &Tz, date: NaiveDate) -> i64 {
    local_ms(tz, date.and_hms_opt(0, 0, 0).expect("mezzanotte esiste sempre"))
}

/// Data e ora locali di un istante (millisecondi dall'epoca Unix).
pub fn local_datetime<Tz: TimeZone>(tz: &Tz, ms: i64) -> NaiveDateTime {
    let utc = DateTime::from_timestamp_millis(ms).unwrap_or_default().naive_utc();
    tz.from_utc_datetime(&utc).naive_local()
}

/// Il giorno locale di un istante.
pub fn local_date<Tz: TimeZone>(tz: &Tz, ms: i64) -> NaiveDate {
    local_datetime(tz, ms).date()
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, Utc};

    use super::*;

    #[test]
    fn mezzanotte_con_il_fuso() {
        let day = NaiveDate::from_ymd_opt(1970, 1, 2).unwrap();
        assert_eq!(midnight_ms(&Utc, day), 86_400_000);
        let rome_winter = FixedOffset::east_opt(3600).unwrap();
        assert_eq!(midnight_ms(&rome_winter, day), 86_400_000 - 3_600_000);
    }
}
