//! Cronologia dell'avvio e misure, come `app/src-tauri/src/avvio.rs`: solo se `LOOKAHEAD_AVVIO`
//! indica un file. Righe "nome valore": per le tappe millisecondi dall'epoca Unix (le legge
//! `tools/misure/misura_avvio.ps1`), per le misure il valore stesso.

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
        valore(name, ms);
    }
}

/// Una misura (o una tappa presa altrove).
pub fn valore(name: &str, value: f64) {
    if let Some(file) = file() {
        let mut file = file.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = writeln!(file, "{name} {value:.2}");
    }
}
