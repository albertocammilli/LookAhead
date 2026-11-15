//! Decodifica del segnale dei timer Stackmat (SpeedStacks, QiYi...) dall'audio.
//!
//! Protocollo (lo stesso gestito da csTimer):
//! - linea seriale a 1200 baud, 8 bit di dati dal meno significativo, 1 bit di start e 1 di
//!   stop; il livello di riposo vale 1. La polarità sul jack cambia da timer a timer: si
//!   riconosce da sola osservando il livello di riposo.
//! - pacchetto da 9 byte (centesimi) o 10 byte (millesimi): stato, cifre del tempo
//!   (M SS cc[c]), checksum = 64 + somma delle cifre, `\n`, `\r`.
//! - stato: `I` azzerato, `A` pronto (luce verde), spazio in corsa, `S` fermo, `L`/`R` una
//!   mano sul sensore, `C` entrambe. Alcuni timer, fermati, mandano `I` con il tempo invece
//!   di `S` e non mandano mai lo stato delle mani. L'intestazione non è nel checksum e un
//!   bit sbagliato basta a fare di `I` una `A`: le mani valgono dal secondo pacchetto uguale
//!   di fila.
//!
//! C'è anche il protocollo "MoYu timer" di csTimer (8000 baud, 24 bit con 6 cifre BCD).
//!
//! L'ingresso audio passa da un condensatore: secondo l'adattatore arriva un'onda quadra che
//! scivola verso lo zero oppure solo un picco breve a ogni fronte (positivo in salita,
//! negativo in discesa). Si riconoscono quindi le transizioni, non i livelli: il segnale dei
//! fronti è il campione meno la media dei precedenti. L'ampiezza cambia anche di 5 volte
//! dentro un pacchetto quando le mani toccano i sensori e il rumore arriva a un terzo dei
//! picchi veri: la soglia segue l'ampiezza locale (qualche bit prima e dopo, con pochi
//! millisecondi di ritardo) e quella dei pacchetti appena passati; un fronte deve essere il
//! picco più alto del suo intorno e, dentro un byte, cadere sulla griglia dei bit.
//!
//! La libreria non apre l'audio: riceve campioni e l'istante dell'ultimo, e restituisce gli
//! stati letti. I conti seguono quelli dell'app Python operazione per operazione, così gli
//! stessi campioni danno gli stessi pacchetti (`tests/golden_stackmat.rs`).

/// Intestazioni valide di un pacchetto.
pub const HEADS: &str = " SILRCA";

/// Soglia: frazione dell'ampiezza locale dei fronti...
const REL_LOCAL: f64 = 0.45;
/// ...e di quella dei pacchetti appena passati (rumore tra i pacchetti)...
const REL_HOLD: f64 = 0.2;
/// ...e mai sotto 6 volte il rumore tipico (mediana).
const NOISE_FLOOR: f64 = 6.0;
/// Ampiezza locale: ±6 bit.
const LOCAL_BITS: f64 = 6.0;
/// Ampiezza recente: ultimi 40 ms.
const HOLD_S: f64 = 0.04;
/// Un fronte è il picco più alto entro ±0,4 bit.
const PEAK_BITS: f64 = 0.4;
/// Dentro un byte i fronti cadono a un numero intero di bit (±0,25).
const GRID_TOL: f64 = 0.25;
/// Segnale perso dopo 1 s senza pacchetti validi.
pub const OFF_AFTER_S: f64 = 1.0;

/// Quale timer è collegato.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Stackmat,
    Moyu,
}

impl Protocol {
    pub fn from_name(name: &str) -> Protocol {
        if name == "moyu" { Protocol::Moyu } else { Protocol::Stackmat }
    }

    fn baud(self) -> f64 {
        match self {
            Protocol::Stackmat => 1200.0,
            Protocol::Moyu => 8000.0,
        }
    }
}

/// Quello che il timer ha detto con un pacchetto (o che il segnale è sparito).
#[derive(Clone, Debug, PartialEq)]
pub struct StackmatState {
    /// Segnale valido presente.
    pub on: bool,
    pub time_ms: u32,
    /// 10 = il timer manda centesimi, 1 = millesimi.
    pub unit: u32,
    pub head: char,
    pub running: bool,
    pub green: bool,
    pub left: bool,
    pub right: bool,
    /// Da 0 (segnale pulito) a 1 (soglia al livello del rumore).
    pub noise: f64,
    /// Istante della fine del pacchetto, nello stesso orologio di `now` in [`Decoder::process`].
    pub stamp: f64,
}

impl Default for StackmatState {
    fn default() -> Self {
        StackmatState {
            on: false,
            time_ms: 0,
            unit: 10,
            head: 'I',
            running: false,
            green: false,
            left: false,
            right: false,
            noise: 1.0,
            stamp: 0.0,
        }
    }
}

/// Arrotonda come `round` di Python (i mezzi vanno al pari).
fn round_py(x: f64) -> f64 {
    x.round_ties_even()
}

/// Il k-esimo valore più grande (1 = il massimo) di una finestra.
fn kth_largest(window: &[f64], k: usize, scratch: &mut Vec<f64>) -> f64 {
    scratch.clear();
    scratch.extend_from_slice(window);
    let at = scratch.len() - k;
    *scratch.select_nth_unstable_by(at, f64::total_cmp).1
}

fn median(values: &[f64], scratch: &mut Vec<f64>) -> f64 {
    scratch.clear();
    scratch.extend_from_slice(values);
    let n = scratch.len();
    if n == 0 {
        return f64::NAN;
    }
    scratch.sort_unstable_by(f64::total_cmp);
    if n % 2 == 1 { scratch[n / 2] } else { (scratch[n / 2 - 1] + scratch[n / 2]) / 2.0 }
}

/// Decoder: riceve l'audio a blocchi e restituisce gli stati nuovi.
pub struct Decoder {
    protocol: Protocol,
    use_header: bool,
    sample_rate: f64,
    /// Campioni per bit.
    spb: f64,
    lag: usize,
    /// Sottoblocchi dell'ampiezza.
    sub: usize,
    half: usize,
    hold: usize,
    peak: usize,
    /// Ritardo della decisione: circa 5 ms a 1200 baud.
    ahead: i64,
    back: i64,
    buf: Vec<f64>,
    /// Indice assoluto del primo campione di `buf`.
    buf_start: i64,
    /// Campioni già esaminati (indice assoluto).
    done: i64,
    /// Livello attuale.
    last_sgn: u8,
    /// Indice assoluto dell'ultimo fronte.
    last_edge: i64,
    /// Bit del livello attuale già emessi.
    emitted: i64,
    last_packet: i64,
    /// Indice assoluto della fine del bit in uscita.
    bit_end: f64,
    /// Indice assoluto dopo l'ultimo campione ricevuto...
    end: i64,
    /// ...e il suo istante: da qui l'istante di ogni pacchetto.
    now: f64,
    distortion: f64,
    /// Intestazione dell'ultimo pacchetto, così come è arrivata.
    prev_raw: char,
    bit_buffer: Vec<u8>,
    byte_buffer: Vec<u8>,
    idle_val: u8,
    last_bit: u8,
    last_bit_length: u32,
    state: StackmatState,
    out: Vec<StackmatState>,
    // spazio di lavoro riusato a ogni blocco
    csum: Vec<f64>,
    edge: Vec<f64>,
    amp: Vec<f64>,
    sbm: Vec<f64>,
    level: Vec<f64>,
    scratch: Vec<f64>,
}

impl Decoder {
    pub fn new(sample_rate: u32, protocol: Protocol, use_header: bool) -> Decoder {
        let mut d = Decoder {
            protocol,
            use_header,
            sample_rate: 0.0,
            spb: 0.0,
            lag: 1,
            sub: 2,
            half: 2,
            hold: 4,
            peak: 1,
            ahead: 0,
            back: 0,
            buf: Vec::new(),
            buf_start: 0,
            done: 0,
            last_sgn: 0,
            last_edge: 0,
            emitted: 0,
            last_packet: 0,
            bit_end: 0.0,
            end: 0,
            now: 0.0,
            distortion: 1.0,
            prev_raw: 'I',
            bit_buffer: Vec::new(),
            byte_buffer: Vec::new(),
            idle_val: 0,
            last_bit: 0,
            last_bit_length: 0,
            state: StackmatState::default(),
            out: Vec::new(),
            csum: Vec::new(),
            edge: Vec::new(),
            amp: Vec::new(),
            sbm: Vec::new(),
            level: Vec::new(),
            scratch: Vec::new(),
        };
        d.set_sample_rate(sample_rate);
        d
    }

    /// Cambia la frequenza di campionamento e riparte dall'audio (i bit già letti restano).
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = f64::from(sample_rate.max(1));
        self.sample_rate = sr;
        self.spb = sr / self.protocol.baud();
        self.lag = ((self.spb / 6.0).ceil() as usize).max(1);
        self.sub = (round_py(self.spb / 2.0) as usize).max(2);
        self.half = (round_py(LOCAL_BITS * self.spb / self.sub as f64) as usize).max(2);
        self.hold = (round_py(HOLD_S * sr / self.sub as f64) as usize).max(4);
        self.peak = (round_py(self.spb * PEAK_BITS) as usize).max(1);
        self.ahead = (self.peak + (self.half + 2) * self.sub) as i64;
        self.back = (self.lag + self.peak + (self.hold + 2) * self.sub) as i64;
        self.buf.clear();
        self.buf_start = 0;
        self.done = 0;
        self.last_sgn = 0;
        self.last_edge = 0;
        self.emitted = 0;
        self.last_packet = 0;
        self.bit_end = 0.0;
        self.end = 0;
        self.now = 0.0;
        self.distortion = 1.0;
    }

    /// L'ultimo stato letto.
    pub fn state(&self) -> &StackmatState {
        &self.state
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate as u32
    }

    /// Elabora un blocco di campioni (mono) e restituisce i nuovi stati. `now` è l'istante
    /// dell'ultimo campione: l'istante di ogni pacchetto si conta all'indietro in campioni,
    /// quindi non risente dei blocchi arrivati in ritardo.
    pub fn process(&mut self, samples: &[f32], now: f64) -> Vec<StackmatState> {
        self.out.clear();
        if samples.is_empty() {
            return Vec::new();
        }
        self.buf.extend(samples.iter().map(|&x| f64::from(x)));
        let start = self.buf_start;
        let end = start + self.buf.len() as i64;
        self.end = end;
        self.now = now;
        let lo = self.done.max(start + (self.lag + self.peak) as i64);
        let hi = end - self.ahead;
        if hi > lo {
            self.edges(start, lo, hi);
            self.done = hi;
            let keep = end - (hi - self.back);
            if keep < self.buf.len() as i64 {
                let drop = self.buf.len() - keep as usize;
                self.buf.drain(..drop);
                self.buf_start = end - keep;
            }
        }
        if self.protocol != Protocol::Moyu
            && self.state.on
            && (self.done - self.last_packet) as f64 > OFF_AFTER_S * self.sample_rate
        {
            self.set_off();
        }
        std::mem::take(&mut self.out)
    }

    /// Trova i fronti tra gli indici assoluti `lo` e `hi` e ne ricava i bit.
    fn edges(&mut self, start: i64, lo: i64, hi: i64) {
        let (lag, sub, half, hold, peak) = (self.lag, self.sub, self.half, self.hold, self.peak);
        let n = self.buf.len();
        // segnale dei fronti: il campione meno la media dei `lag` precedenti
        self.csum.clear();
        self.csum.push(0.0);
        let mut total = 0.0;
        for &x in &self.buf {
            total += x;
            self.csum.push(total);
        }
        self.edge.clear();
        self.edge.resize(n, 0.0);
        for i in lag..n {
            self.edge[i] = self.buf[i] - (self.csum[i] - self.csum[i - lag]) / lag as f64;
        }
        self.amp.clear();
        self.amp.extend(self.edge.iter().map(|v| v.abs()));
        // massimo di ogni sottoblocco (allineati agli indici assoluti)
        let sub_i = sub as i64;
        let off = (start.div_euclid(sub_i) + i64::from(start.rem_euclid(sub_i) != 0)) * sub_i - start;
        let off = off as usize;
        let nsb = if n > off { (n - off) / sub } else { 0 };
        if nsb == 0 {
            return;
        }
        self.sbm.clear();
        for k in 0..nsb {
            let block = &self.amp[off + k * sub..off + (k + 1) * sub];
            self.sbm.push(block.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        }
        // ampiezza locale (il 2° massimo entro ±half: un click isolato non conta)
        // e recente (il 3° massimo degli ultimi `hold` sottoblocchi); fuori dai bordi zero
        self.level.clear();
        let mut window: Vec<f64> = Vec::with_capacity((2 * half + 1).max(hold));
        for k in 0..nsb {
            window.clear();
            for t in k as i64 - half as i64..=k as i64 + half as i64 {
                window.push(if t >= 0 && (t as usize) < nsb { self.sbm[t as usize] } else { 0.0 });
            }
            let local = kth_largest(&window, 2, &mut self.scratch);
            window.clear();
            for t in k as i64 + 1 - hold as i64..=k as i64 {
                window.push(if t >= 0 { self.sbm[t as usize] } else { 0.0 });
            }
            let recent = kth_largest(&window, 3, &mut self.scratch);
            self.level.push((REL_LOCAL * local).max(REL_HOLD * recent));
        }
        let j0 = (lo - start) as usize;
        let j1 = (hi - start) as usize;
        let from = j0.saturating_sub(half * sub);
        let to = (j1 + half * sub).min(n);
        let floor = (NOISE_FLOOR * median(&self.amp[from..to], &mut self.scratch)).max(1e-4);
        let mut thr_max = f64::NEG_INFINITY;
        let mut candidates: Vec<usize> = Vec::new();
        for j in j0..j1 {
            let sb = if j < off { 0 } else { ((j - off) / sub).min(nsb - 1) };
            let thr = self.level[sb].max(floor);
            thr_max = thr_max.max(thr);
            let a = self.amp[j];
            if a < thr {
                continue;
            }
            let top = self.amp[j - peak..=j + peak].iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if a >= top {
                candidates.push(j);
            }
        }
        self.distortion = (floor / thr_max.max(1e-12)).min(1.0);
        let spb = self.spb;
        for j in candidates {
            let lvl = u8::from(self.edge[j] > 0.0);
            if lvl == self.last_sgn {
                continue; // nessun cambio di livello: rumore
            }
            let at = start + j as i64;
            let nbits = (at - self.last_edge) as f64 / spb;
            if nbits < 0.6 {
                continue;
            }
            if nbits < 9.5 && (nbits - round_py(nbits)).abs() > GRID_TOL {
                continue; // fuori dalla griglia dei bit: rumore
            }
            let upto = round_py(nbits) as i64;
            for k in self.emitted..upto {
                self.bit_end = self.last_edge as f64 + (k + 1) as f64 * spb;
                self.bit(self.last_sgn);
            }
            self.last_sgn = lvl;
            self.last_edge = at;
            self.emitted = 0;
        }
        // livello costante lungo: emette i bit via via (serve a riconoscere il riposo)
        while (hi - self.last_edge) as f64 - self.emitted as f64 * spb > spb * 2.0 {
            self.bit_end = self.last_edge as f64 + (self.emitted + 1) as f64 * spb;
            self.bit(self.last_sgn);
            self.emitted += 1;
        }
    }

    // -- bit -> byte -------------------------------------------------------------------------

    fn bit(&mut self, bit: u8) {
        if self.protocol == Protocol::Moyu {
            self.bit_moyu(bit);
            return;
        }
        self.bit_buffer.push(bit);
        if bit != self.last_bit {
            self.last_bit = bit;
            self.last_bit_length = 1;
        } else {
            self.last_bit_length += 1;
        }
        if self.last_bit_length > 10 {
            // riposo
            self.idle_val = bit;
            self.bit_buffer.clear();
            self.byte_buffer.clear();
        } else if self.bit_buffer.len() == 10 {
            if self.bit_buffer[0] == self.idle_val || self.bit_buffer[9] != self.idle_val {
                self.bit_buffer.remove(0);
            } else {
                let mut val = 0u8;
                for k in (1..=8).rev() {
                    val = (val << 1) | u8::from(self.bit_buffer[k] == self.idle_val);
                }
                self.byte_buffer.push(val);
                self.decode();
                self.bit_buffer.clear();
            }
        }
    }

    fn decode(&mut self) {
        let n = self.byte_buffer.len();
        if n != 9 && n != 10 {
            return;
        }
        let head = self.byte_buffer[0] as char;
        if !self.byte_buffer[0].is_ascii() || !HEADS.contains(head) {
            return;
        }
        let digits = &self.byte_buffer[1..n - 3];
        if !digits.iter().all(u8::is_ascii_digit) {
            return;
        }
        let dg: Vec<u32> = digits.iter().map(|b| u32::from(b - b'0')).collect();
        if 64 + dg.iter().sum::<u32>() != u32::from(self.byte_buffer[n - 3]) {
            return;
        }
        let mut ms = dg[0] * 60_000 + (dg[1] * 10 + dg[2]) * 1000 + dg[3] * 100 + dg[4] * 10;
        if n == 10 {
            ms += dg[5];
        }
        self.push(head, ms, if n == 9 { 10 } else { 1 });
    }

    fn bit_moyu(&mut self, bit: u8) {
        if self.last_bit != self.idle_val && self.last_bit_length == 1 {
            self.bit_buffer.push(bit);
            if self.bit_buffer.len() == 24 {
                let mut t = 0u32;
                for i in (0..6).rev() {
                    t *= 10;
                    for j in 0..4 {
                        t += u32::from(self.bit_buffer[i * 4 + j]) << j;
                    }
                }
                self.bit_buffer.clear();
                self.push('S', t, 1);
            }
        }
        if bit != self.last_bit {
            self.last_bit = bit;
            self.last_bit_length = 1;
        } else {
            self.last_bit_length += 1;
        }
        if self.last_bit_length > 10 {
            self.idle_val = bit;
            self.bit_buffer.clear();
            if self.last_bit_length > 1000 && self.state.on {
                self.set_off();
            } else if self.last_bit_length > 4000 {
                self.last_bit_length = 1000;
                self.emit_same();
            }
        }
    }

    // -- stati -------------------------------------------------------------------------------

    /// Istante della fine del bit appena letto.
    fn stamp(&self) -> f64 {
        self.now - (self.end as f64 - self.bit_end) / self.sample_rate
    }

    fn push(&mut self, head: char, ms: u32, unit: u32) {
        let mut head = if self.use_header { head } else { 'S' };
        // Le mani sui sensori durano molti pacchetti: L, R, C o A arrivata una volta sola è
        // quasi sempre un bit sbagliato (lampi rossi e verdi prima della solve). Fino alla
        // conferma resta l'intestazione di prima, e dopo una corsa il timer è fermo.
        let raw = head;
        if "LRCA".contains(raw) && raw != self.prev_raw {
            head = if self.state.head != ' ' { self.state.head } else { 'S' };
        }
        self.prev_raw = raw;
        // Senza intestazione conta il tempo che cresce, ma non dal primo pacchetto (anche dopo
        // un segnale perso): un tempo fermo riletto sembrerebbe cresciuto rispetto al vecchio.
        let old = &self.state;
        let inc = if !old.on {
            false
        } else if unit == old.unit {
            ms > old.time_ms
        } else {
            ms / 10 > old.time_ms / 10
        };
        // Con l'intestazione è in corsa solo lo spazio: il tempo fermo arriva con 'S' o,
        // secondo il timer, con 'I', già dal primo pacchetto.
        let with_header = self.use_header && self.protocol != Protocol::Moyu;
        let st = StackmatState {
            on: true,
            time_ms: ms,
            unit,
            head,
            running: if with_header { head == ' ' } else { inc },
            green: head == 'A',
            left: "LAC".contains(head),
            right: "RAC".contains(head),
            noise: self.distortion.min(1.0),
            stamp: self.stamp(),
        };
        self.state = st.clone();
        self.last_packet = self.done;
        self.out.push(st);
    }

    fn set_off(&mut self) {
        let st = StackmatState {
            on: false,
            time_ms: self.state.time_ms,
            unit: self.state.unit,
            head: self.state.head,
            noise: self.distortion.min(1.0),
            stamp: self.now,
            ..StackmatState::default()
        };
        self.state = st.clone();
        self.out.push(st);
    }

    fn emit_same(&mut self) {
        let st = StackmatState { noise: self.distortion.min(1.0), stamp: self.stamp(), ..self.state.clone() };
        self.state = st.clone();
        self.out.push(st);
    }
}

// -- sintesi di un segnale (per i test e per la prova dell'ingresso audio) -------------------

/// I byte di un pacchetto Stackmat: intestazione, cifre, checksum, a capo.
pub fn encode_packet(head: char, ms: u32, ms_digits: bool) -> Vec<u8> {
    let (m, rest) = (ms / 60_000, ms % 60_000);
    let (s, frac) = (rest / 1000, rest % 1000);
    let mut digits = vec![m % 10, s / 10, s % 10, frac / 100, frac / 10 % 10];
    if ms_digits {
        digits.push(frac % 10);
    }
    let mut out = vec![head as u8];
    out.extend(digits.iter().map(|d| b'0' + *d as u8));
    out.push((64 + digits.iter().sum::<u32>()) as u8);
    out.extend_from_slice(b"\n\r");
    out
}

/// Onda quadra ideale (±1) dei pacchetti, con `gap_bits` di riposo tra l'uno e l'altro.
pub fn synthesize(packets: &[Vec<u8>], sample_rate: u32, gap_bits: usize, polarity: f32, baud: u32) -> Vec<f32> {
    let mut bits: Vec<u8> = vec![1; 40];
    for p in packets {
        for &b in p {
            bits.push(0);
            bits.extend((0..8).map(|k| (b >> k) & 1));
            bits.push(1);
        }
        bits.extend(std::iter::repeat_n(1, gap_bits));
    }
    let spb = f64::from(sample_rate) / f64::from(baud);
    let n = (bits.len() as f64 * spb) as usize;
    (0..n)
        .map(|i| {
            let at = ((i as f64 / spb) as usize).min(bits.len() - 1);
            (f32::from(bits[at]) * 2.0 - 1.0) * polarity
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(sig: &[f32], block: usize, sample_rate: u32, protocol: Protocol, use_header: bool) -> Vec<StackmatState> {
        let mut dec = Decoder::new(sample_rate, protocol, use_header);
        let mut out = Vec::new();
        let mut at = 0;
        while at < sig.len() {
            let end = (at + block).min(sig.len());
            out.extend(dec.process(&sig[at..end], end as f64 / f64::from(sample_rate)));
            at = end;
        }
        out
    }

    fn stops_of(states: &[StackmatState]) -> Vec<u32> {
        states.windows(2).filter(|w| w[0].running && !w[1].running).map(|w| w[1].time_ms).collect()
    }

    fn packets(seq: &[(char, u32)], ms_digits: bool) -> Vec<Vec<u8>> {
        seq.iter().map(|&(h, t)| encode_packet(h, t, ms_digits)).collect()
    }

    fn sequence() -> Vec<(char, u32)> {
        let mut seq = vec![('I', 0); 3];
        seq.extend([('A', 0); 2]);
        seq.extend((0..2000).step_by(107).map(|t| (' ', t)));
        seq
    }

    #[test]
    fn pacchetto_con_checksum() {
        assert_eq!(encode_packet('S', 83_450, false), b"S12345O\n\r");
        assert_eq!(encode_packet(' ', 5_678, true), b" 005678Z\n\r");
    }

    #[test]
    fn onda_quadra_con_le_due_polarita() {
        let mut seq = vec![('I', 0); 3];
        seq.extend([('A', 0); 2]);
        seq.extend((0..2000).step_by(150).map(|t| (' ', t)));
        seq.extend([('S', 2345); 4]);
        for polarity in [1.0, -1.0] {
            let sig: Vec<f32> = synthesize(&packets(&seq, false), 48_000, 20, polarity, 1200).iter().map(|x| x * 0.2).collect();
            assert_eq!(stops_of(&decode(&sig, 1024, 48_000, Protocol::Stackmat, true)), [2340]);
        }
    }

    #[test]
    fn istante_dei_pacchetti_contato_in_campioni() {
        // l'istante di un pacchetto non dipende da come arrivano i blocchi dell'audio
        let pk = packets(&sequence(), false);
        let sig: Vec<f32> = synthesize(&pk, 48_000, 30, 1.0, 1200).iter().map(|x| x * 0.05).collect();
        let stamps: Vec<Vec<f64>> = [480, 2400, 4096]
            .iter()
            .map(|&b| decode(&sig, b, 48_000, Protocol::Stackmat, true).iter().map(|s| s.stamp).collect())
            .collect();
        assert_eq!(stamps[0].len(), pk.len() - 1);
        for other in &stamps[1..] {
            assert_eq!(other.len(), stamps[0].len());
            assert!(other.iter().zip(&stamps[0]).all(|(a, b)| (a - b).abs() < 1e-6));
        }
        // fine del pacchetto i: 40 bit di riposo, poi 90 bit di dati e 30 di pausa per pacchetto
        for (i, got) in stamps[0].iter().enumerate() {
            let want = (40 + (i + 1) * 120 + 90) as f64 / 1200.0;
            assert!((got - want).abs() < 0.001, "pacchetto {i}: {got} invece di {want}");
        }
    }

    #[test]
    fn le_mani_valgono_dal_secondo_pacchetto() {
        // l'intestazione non è nel checksum: un bit sbagliato fa di 'I' una 'A' (lampo verde)
        let mut seq = vec![('I', 0); 3];
        seq.push(('A', 0));
        seq.extend([('I', 0); 2]);
        seq.extend([('C', 0); 3]);
        seq.extend([('A', 0); 3]);
        seq.extend([(' ', 100), (' ', 207), ('C', 300), ('I', 300), ('I', 300)]);
        let sig: Vec<f32> = synthesize(&packets(&seq, false), 48_000, 30, 1.0, 1200).iter().map(|x| x * 0.05).collect();
        let states: Vec<StackmatState> =
            decode(&sig, 1024, 48_000, Protocol::Stackmat, true).into_iter().filter(|s| s.on).collect();
        assert!(states.len() >= seq.len() - 1);
        // A isolata: resta I; C e A vere dal secondo pacchetto; C dopo la corsa: fermo
        let tail = &states[states.len() - 14..];
        assert_eq!(tail.iter().map(|s| s.head).collect::<String>(), "IIIICCCAA  SII");
        assert_eq!(tail.iter().filter(|s| s.green).count(), 2);
        assert_eq!(stops_of(&states), [300]);
    }

    #[test]
    fn tempo_fermo_riletto_senza_intestazione() {
        // senza intestazione è in corsa il tempo che cresce: quando il segnale torna, un tempo
        // fermo riletto non è cresciuto (sembrava una corsa e diventava una solve fantasma)
        let mut sig = synthesize(&packets(&[('S', 0); 3], false), 48_000, 30, 1.0, 1200);
        sig.extend(std::iter::repeat_n(0.0, 72_000));
        sig.extend(synthesize(&packets(&[('S', 5230); 4], false), 48_000, 30, 1.0, 1200));
        let sig: Vec<f32> = sig.iter().map(|x| x * 0.05).collect();
        let states = decode(&sig, 1024, 48_000, Protocol::Stackmat, false);
        assert!(states.iter().any(|s| !s.on)); // segnale perso nel silenzio
        assert!(states.iter().any(|s| s.on && s.time_ms == 5230));
        assert!(!states.iter().any(|s| s.running));
    }
}
