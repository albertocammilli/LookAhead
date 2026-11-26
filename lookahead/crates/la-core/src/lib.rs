//! Tempi, penalità, statistiche, analisi, obiettivi, gara, ricerca e annulla.
//!
//! Nessuna dipendenza dall'interfaccia: lo stesso codice gira su PC e Android.

pub mod analysis;
pub mod calendar;
pub mod competition;
pub mod events;
pub mod goals;
pub mod insights;
pub mod model;
pub mod progress;
pub mod search;
pub mod settings;
pub mod stats;
pub mod timefmt;
pub mod timer;
pub mod undo;
pub mod value;

pub use value::{Ms, PLUS2_MS, Penalty, Val};

/// Nome dell'applicazione mostrato nell'interfaccia.
pub const APP_NAME: &str = "Look Ahead";
