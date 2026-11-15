//! Tempi, penalità, statistiche, analisi, obiettivi, gara, ricerca e annulla.
//!
//! Nessuna dipendenza dall'interfaccia: lo stesso codice gira su PC e Android.

pub mod stats;
pub mod timefmt;
pub mod value;

pub use value::{Ms, PLUS2_MS, Penalty, Val};

/// Nome dell'applicazione mostrato nell'interfaccia.
pub const APP_NAME: &str = "Look Ahead";
