//! Cronologia dell'avvio, solo se `LOOKAHEAD_AVVIO` indica un file: una riga per tappa,
//! "nome millisecondi", con i millisecondi dall'epoca Unix (lo stesso orologio di
//! `performance.timeOrigin` nella pagina e di chi lancia l'app). Senza la variabile non costa
//! nulla. La legge `tools/misure/misura_avvio.ps1`.

use std::fs::File;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

fn file() -> Option<&'static Mutex<File>> {
    static FILE: OnceLock<Option<Mutex<File>>> = OnceLock::new();
    FILE.get_or_init(|| std::env::var_os("LOOKAHEAD_AVVIO").and_then(|path| File::create(path).ok()).map(Mutex::new)).as_ref()
}

/// Una tappa, adesso.
pub fn mark(name: &str) {
    if file().is_some() {
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        mark_at(name, ms);
    }
}

/// Una tappa misurata altrove (nella pagina), in millisecondi dall'epoca Unix.
pub fn mark_at(name: &str, ms: f64) {
    if let Some(file) = file() {
        let name: String = name.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect();
        let mut file = file.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = writeln!(file, "{name} {ms:.1}");
    }
}
