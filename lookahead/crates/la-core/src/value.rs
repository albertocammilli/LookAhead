//! Tipi di base: millisecondi, penalità e valore di una solve o di una media.

use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Tempo in millisecondi interi.
pub type Ms = i64;

/// I due secondi di un +2.
pub const PLUS2_MS: Ms = 2000;

/// Penalità di una solve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Penalty {
    #[default]
    Ok,
    Plus2,
    Dnf,
}

impl Penalty {
    /// Dal codice dei file dell'app Python: 0, 2000 (+2), -1 (DNF). Un codice sconosciuto
    /// vale "nessuna penalità", come nel caricamento dei vecchi file.
    pub fn from_code(code: i64) -> Penalty {
        match code {
            2000 => Penalty::Plus2,
            -1 => Penalty::Dnf,
            _ => Penalty::Ok,
        }
    }

    /// Il codice dei file dell'app Python.
    pub fn code(self) -> i64 {
        match self {
            Penalty::Ok => 0,
            Penalty::Plus2 => 2000,
            Penalty::Dnf => -1,
        }
    }
}

/// Valore di una solve o di una media: un tempo, un DNF, oppure niente (per esempio l'ao5
/// delle prime quattro solve).
///
/// Occupa otto byte e si ordina come serve alle statistiche: niente < tempi < DNF.
/// In JSON è un numero, la stringa `"DNF"` o `null`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Val(i64);

impl Val {
    /// Valore che manca.
    pub const NONE: Val = Val(i64::MIN);
    /// DNF: peggiore di qualsiasi tempo.
    pub const DNF: Val = Val(i64::MAX);

    /// Un tempo in millisecondi.
    pub const fn time(ms: Ms) -> Val {
        debug_assert!(ms != i64::MIN && ms != i64::MAX);
        Val(ms)
    }

    /// I millisecondi, se è un tempo.
    pub const fn ms(self) -> Option<Ms> {
        if self.0 == i64::MIN || self.0 == i64::MAX {
            None
        } else {
            Some(self.0)
        }
    }

    pub const fn is_none(self) -> bool {
        self.0 == i64::MIN
    }

    pub const fn is_dnf(self) -> bool {
        self.0 == i64::MAX
    }

    pub const fn is_time(self) -> bool {
        self.ms().is_some()
    }
}

impl fmt::Debug for Val {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.ms() {
            Some(ms) => write!(f, "{ms}"),
            None if self.is_dnf() => f.write_str("DNF"),
            None => f.write_str("-"),
        }
    }
}

impl Serialize for Val {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.ms() {
            Some(ms) => serializer.serialize_i64(ms),
            None if self.is_dnf() => serializer.serialize_str("DNF"),
            None => serializer.serialize_none(),
        }
    }
}

impl<'de> Deserialize<'de> for Val {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Val, D::Error> {
        struct ValVisitor;

        impl Visitor<'_> for ValVisitor {
            type Value = Val;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("un numero di millisecondi, \"DNF\" o null")
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Val, E> {
                if v == i64::MIN || v == i64::MAX {
                    return Err(E::custom("tempo fuori dai limiti"));
                }
                Ok(Val::time(v))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Val, E> {
                let v = i64::try_from(v).map_err(|_| E::custom("tempo fuori dai limiti"))?;
                self.visit_i64(v)
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Val, E> {
                if v == "DNF" {
                    Ok(Val::DNF)
                } else {
                    Err(E::custom("stringa diversa da \"DNF\""))
                }
            }

            fn visit_unit<E: de::Error>(self) -> Result<Val, E> {
                Ok(Val::NONE)
            }

            fn visit_none<E: de::Error>(self) -> Result<Val, E> {
                Ok(Val::NONE)
            }
        }

        deserializer.deserialize_any(ValVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordine_niente_tempi_dnf() {
        let mut v = vec![Val::DNF, Val::time(12340), Val::NONE, Val::time(0), Val::time(9990)];
        v.sort();
        assert_eq!(v, [Val::NONE, Val::time(0), Val::time(9990), Val::time(12340), Val::DNF]);
    }

    #[test]
    fn json_andata_e_ritorno() {
        let v = vec![Val::time(12340), Val::DNF, Val::NONE];
        let text = serde_json::to_string(&v).unwrap();
        assert_eq!(text, r#"[12340,"DNF",null]"#);
        assert_eq!(serde_json::from_str::<Vec<Val>>(&text).unwrap(), v);
    }

    #[test]
    fn codici_delle_penalità() {
        for p in [Penalty::Ok, Penalty::Plus2, Penalty::Dnf] {
            assert_eq!(Penalty::from_code(p.code()), p);
        }
        assert_eq!(Penalty::from_code(7), Penalty::Ok);
    }
}
