//! Ingresso audio dello Stackmat: un thread apre il microfono, passa i campioni al decoder
//! (`la-stackmat`) e consegna ciò che il timer ha detto. Niente qui conosce Tauri o lo stato
//! dell'app: chi ascolta riceve [`AudioEvent`].
//!
//! Gli istanti dei pacchetti sono secondi dall'avvio dell'ascolto ([`Listener::elapsed`] dà
//! "adesso" sullo stesso orologio): chi li usa li porta sul proprio.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use la_stackmat::{Decoder, Protocol, StackmatState};
use serde::Serialize;

/// Come ascoltare.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioConfig {
    /// Nome del dispositivo; vuoto = quello predefinito del sistema.
    pub device: String,
    pub protocol: Protocol,
    pub use_header: bool,
    /// Canale da leggere se il dispositivo ne ha più di uno.
    pub channel: usize,
}

/// Lo stato dell'ascolto, per l'indicatore dell'interfaccia.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AudioStatus {
    /// `off`, `nodevice`, `nosignal`, `ok`, `error`.
    pub code: &'static str,
    /// Il dispositivo in ascolto, o il messaggio dell'errore.
    pub detail: String,
}

impl AudioStatus {
    pub fn off() -> AudioStatus {
        AudioStatus { code: "off", detail: String::new() }
    }
}

pub enum AudioEvent {
    /// Un pacchetto (o "segnale perso"), con l'istante in secondi dall'avvio dell'ascolto.
    State(StackmatState),
    Status(AudioStatus),
    /// Livello del segnale, da 0 a 1, dieci volte al secondo.
    Level(f32),
}

/// I nomi dei dispositivi di ingresso.
pub fn input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.input_devices() else { return Vec::new() };
    devices.filter_map(|d| d.description().ok().map(|desc| desc.name().to_owned())).collect()
}

/// L'ascolto in corso: si ferma quando viene lasciato cadere.
pub struct Listener {
    stop: Arc<AtomicBool>,
    epoch: Instant,
}

impl Listener {
    /// Apre il dispositivo in un thread suo e consegna gli eventi a `sink`.
    pub fn start(config: AudioConfig, sink: impl Fn(AudioEvent, f64) + Send + 'static) -> Listener {
        let stop = Arc::new(AtomicBool::new(false));
        let epoch = Instant::now();
        let flag = Arc::clone(&stop);
        thread::Builder::new()
            .name("stackmat".to_owned())
            .spawn(move || {
                let now = || epoch.elapsed().as_secs_f64();
                if let Err(status) = listen(&config, &flag, epoch, &sink) {
                    sink(AudioEvent::Status(status), now());
                }
            })
            .expect("thread dello Stackmat");
        Listener { stop, epoch }
    }

    /// Adesso, sull'orologio degli istanti dei pacchetti.
    pub fn elapsed(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn error(detail: impl ToString) -> AudioStatus {
    AudioStatus { code: "error", detail: detail.to_string() }
}

/// Un blocco di campioni del canale scelto, con l'istante in cui è arrivato.
type Chunk = (Vec<f32>, Instant);

fn listen(config: &AudioConfig, stop: &AtomicBool, epoch: Instant, sink: &dyn Fn(AudioEvent, f64)) -> Result<(), AudioStatus> {
    let now = || epoch.elapsed().as_secs_f64();
    let host = cpal::default_host();
    let name_of = |d: &cpal::Device| d.description().ok().map(|desc| desc.name().to_owned());
    let named = host.input_devices().ok().and_then(|mut all| all.find(|d| !config.device.is_empty() && name_of(d).as_deref() == Some(&config.device)));
    let device = named.or_else(|| host.default_input_device()).ok_or(AudioStatus { code: "nodevice", detail: String::new() })?;
    let name = name_of(&device).unwrap_or_default();
    let supported = device.default_input_config().map_err(error)?;
    let format = supported.sample_format();
    let stream_config: StreamConfig = supported.config();
    let channels = usize::from(stream_config.channels).max(1);
    let channel = config.channel.min(channels - 1);
    let rate = stream_config.sample_rate;

    let (tx, rx) = mpsc::channel::<Chunk>();
    // il canale scelto, in numeri da -1 a 1
    fn pick<T: Copy>(data: &[T], channels: usize, channel: usize, to_f32: impl Fn(T) -> f32) -> Vec<f32> {
        data.chunks_exact(channels).map(|frame| to_f32(frame[channel])).collect()
    }
    let on_error = |_err: cpal::Error| {};
    let stream = match format {
        SampleFormat::F32 => {
            device.build_input_stream(stream_config, move |data: &[f32], _: &_| drop(tx.send((pick(data, channels, channel, |v| v), Instant::now()))), on_error, None)
        }
        SampleFormat::I16 => device.build_input_stream(
            stream_config,
            move |data: &[i16], _: &_| drop(tx.send((pick(data, channels, channel, |v| f32::from(v) / 32768.0), Instant::now()))),
            on_error,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            stream_config,
            move |data: &[i32], _: &_| drop(tx.send((pick(data, channels, channel, |v| v as f32 / 2_147_483_648.0), Instant::now()))),
            on_error,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            stream_config,
            move |data: &[u16], _: &_| drop(tx.send((pick(data, channels, channel, |v| (f32::from(v) - 32768.0) / 32768.0), Instant::now()))),
            on_error,
            None,
        ),
        SampleFormat::U8 => device.build_input_stream(
            stream_config,
            move |data: &[u8], _: &_| drop(tx.send((pick(data, channels, channel, |v| (f32::from(v) - 128.0) / 128.0), Instant::now()))),
            on_error,
            None,
        ),
        other => return Err(error(format!("formato audio non gestito: {other}"))),
    }
    .map_err(error)?;
    stream.play().map_err(error)?;

    let listening = || AudioStatus { code: "nosignal", detail: name.clone() };
    let mut status = listening();
    sink(AudioEvent::Status(status.clone()), now());
    let mut decoder = Decoder::new(rate, config.protocol, config.use_header);
    let mut was_on = false;
    let mut peak = 0f32;
    let mut last_level = Instant::now();
    let mut last_data = Instant::now();
    let mut set_status = |next: AudioStatus, at: f64| {
        if next != status {
            status = next.clone();
            sink(AudioEvent::Status(next), at);
        }
    };
    while !stop.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok((samples, at)) => {
                last_data = Instant::now();
                peak = samples.iter().fold(peak, |m, v| m.max(v.abs()));
                let chunk_now = at.duration_since(epoch).as_secs_f64();
                for state in decoder.process(&samples, chunk_now) {
                    if state.on != was_on {
                        was_on = state.on;
                        set_status(if state.on { AudioStatus { code: "ok", detail: name.clone() } } else { listening() }, now());
                    }
                    sink(AudioEvent::State(state), now());
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                // il microfono non manda niente: di solito sono i permessi di Windows
                if last_data.elapsed() > Duration::from_millis(1500) {
                    set_status(error("nessun dato dal microfono"), now());
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Err(error("ingresso audio chiuso")),
        }
        if last_level.elapsed() >= Duration::from_millis(100) {
            last_level = Instant::now();
            sink(AudioEvent::Level(peak.min(1.0)), now());
            peak *= 0.5;
        }
    }
    drop(stream);
    if was_on {
        // l'ascolto si chiude con il segnale ancora presente: per il timer è un segnale perso
        sink(AudioEvent::State(StackmatState::default()), now());
    }
    sink(AudioEvent::Status(AudioStatus::off()), now());
    Ok(())
}
