//! Quanto tardi arriva la barra spaziatrice all'interfaccia (solo con `LOOKAHEAD_PROTO_SONDA=<giri>`).
//!
//! Slint e winit non danno l'istante dell'evento: il timer usa quello in cui il gestore lo vede.
//! Qui la barra la preme `SendInput` (annotando l'istante in cui Windows la riceve) e il gestore
//! annota quando arriva a Slint: la differenza è il ritardo che finirebbe nel tempo. Il ritardo
//! della tastiera stessa (USB) viene prima e vale per qualsiasi app.
//!
//! Ogni tasto parte solo se la finestra del prototipo è in primo piano: non deve finire in
//! un'altra app. (Un hook di tastiera a basso livello installato da questo processo non veniva
//! mai chiamato per i tasti iniettati: per questo si misura da `SendInput`.)

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_SPACE};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow};

use crate::avvio;

static ATTIVA: AtomicBool = AtomicBool::new(false);
/// (giù, istante) di ogni tasto inviato e di ogni tasto visto dal gestore (con lo stato del timer).
static INVIATI: Mutex<Vec<(bool, Instant)>> = Mutex::new(Vec::new());
static GESTORE: Mutex<Vec<(bool, Instant, &'static str)>> = Mutex::new(Vec::new());

/// Il gestore di Slint ha visto la barra; `stato` è quello del timer prima del tasto.
pub fn gestito(giu: bool, quando: Instant, stato: &'static str) {
    if ATTIVA.load(Ordering::Relaxed) {
        GESTORE.lock().unwrap().push((giu, quando, stato));
    }
}

fn finestra() -> HWND {
    let titolo: Vec<u16> = crate::TITOLO.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: titolo terminato da zero; nessun nome di classe
    unsafe { FindWindowW(std::ptr::null(), titolo.as_ptr()) }
}

/// Preme o rilascia la barra, ma solo se la finestra del prototipo è in primo piano.
fn premi(giu: bool, finestra: HWND) -> bool {
    // SAFETY: nessun argomento
    if unsafe { GetForegroundWindow() } != finestra {
        return false;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_SPACE, wScan: 0, dwFlags: if giu { 0 } else { KEYEVENTF_KEYUP }, time: 0, dwExtraInfo: 0 } },
    };
    INVIATI.lock().unwrap().push((giu, Instant::now()));
    // SAFETY: un solo INPUT valido, con la sua dimensione
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    true
}

/// `giri` solve con la barra (tenuta, partenza, stop), poi i risultati. Gira in un thread suo.
pub fn premi_da_solo(giri: usize) {
    let finestra = finestra();
    ATTIVA.store(true, Ordering::Relaxed);
    thread::sleep(Duration::from_millis(300));
    'giri: for _ in 0..giri {
        for (giu, pausa) in [(true, 450), (false, 500), (true, 60), (false, 400)] {
            if !premi(giu, finestra) {
                avvio::valore("sonda_finestra_non_in_primo_piano", 1.0);
                break 'giri;
            }
            thread::sleep(Duration::from_millis(pausa));
        }
    }
    thread::sleep(Duration::from_millis(200));
    ATTIVA.store(false, Ordering::Relaxed);
    scrivi();
}

fn mediana(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// I ritardi per stato del timer (riposo, pronto = partenza, in corsa = stop...), in ms.
fn scrivi() {
    let inviati = INVIATI.lock().unwrap().clone();
    let gestore = GESTORE.lock().unwrap().clone();
    avvio::valore("sonda_inviati_n", inviati.len() as f64);
    avvio::valore("sonda_gestore_n", gestore.len() as f64);
    let mut per_stato: Vec<(String, Vec<f64>)> = Vec::new();
    for ((g1, t1), (g2, t2, stato)) in inviati.iter().zip(&gestore) {
        if g1 != g2 {
            avvio::valore("sonda_ordine_diverso", 1.0);
            break;
        }
        let nome = format!("{}_{}", if *g2 { "giu" } else { "su" }, stato);
        let ms = t2.saturating_duration_since(*t1).as_secs_f64() * 1000.0;
        match per_stato.iter_mut().find(|(n, _)| *n == nome) {
            Some((_, v)) => v.push(ms),
            None => per_stato.push((nome, vec![ms])),
        }
    }
    for (nome, mut v) in per_stato {
        let max = v.iter().cloned().fold(0.0, f64::max);
        avvio::valore(&format!("tasto_{nome}_n"), v.len() as f64);
        avvio::valore(&format!("tasto_{nome}_mediana_ms"), mediana(&mut v));
        avvio::valore(&format!("tasto_{nome}_max_ms"), max);
    }
}
