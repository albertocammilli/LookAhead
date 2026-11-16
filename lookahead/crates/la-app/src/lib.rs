//! Stato dell'app di Look Ahead, senza interfaccia: sessioni, timer, scramble, trainer, gara,
//! obiettivi, Profilo, backup, disegni dei puzzle e ascolto dello Stackmat.
//!
//! Lo usano sia l'app Tauri (`app/src-tauri`, che lo espone con i comandi) sia l'interfaccia
//! nativa (`native/`, che lo chiama direttamente). Tutto parte da [`core::Core`].

pub mod audio;
pub mod avvio;
pub mod core;
pub mod preview;
pub mod scrambles;
