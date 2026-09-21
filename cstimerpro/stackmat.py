"""Decodifica del segnale dei timer Stackmat (SpeedStacks, QiYi...) dall'audio.

Protocollo (lo stesso gestito da csTimer, src/js/hardware/stackmat.js):
- linea seriale a 1200 baud, 8 bit di dati LSB-first, 1 bit di start e 1 di
  stop; il livello di riposo ("mark") vale 1. La polarità sul jack cambia da
  timer a timer: viene rilevata da sola osservando il livello di riposo.
- pacchetto da 9 byte (Gen2/Gen3, QiYi: centesimi) o 10 byte (Gen4/Gen5:
  millesimi): stato, cifre del tempo (M SS cc[c]), checksum = 64 + somma
  delle cifre, '\\n', '\\r'.
- stato: 'I' azzerato, 'A' pronto (luce verde), ' ' in corsa, 'S' fermo,
  'L'/'R' una mano sul sensore, 'C' entrambe le mani.

È supportato anche il protocollo "MoYu timer" di csTimer (8000 baud,
24 bit con 6 cifre BCD).

L'ingresso audio passa quasi sempre da un condensatore di disaccoppiamento,
quindi un livello costante "scivola" verso lo zero: come csTimer si
riconoscono le transizioni (variazione rapida del segnale) invece dei livelli.
Il modulo non dipende da Qt.
"""

from __future__ import annotations

import math
import time
from dataclasses import dataclass, field

import numpy as np

HEADS = " SILRCA"


@dataclass
class StackmatState:
    on: bool = False              # segnale valido presente
    time_ms: int = 0
    unit: int = 10                # 10 = centesimi, 1 = millesimi
    head: str = "I"
    running: bool = False
    green: bool = False
    left: bool = False
    right: bool = False
    noise: float = 1.0
    stamp: float = field(default_factory=time.perf_counter)


class StackmatDecoder:
    THRESHOLD_SCHM = 0.2
    THRESHOLD_EDGE = 0.7

    def __init__(self, sample_rate: int, protocol: str = "stackmat", use_header: bool = True):
        self.protocol = protocol
        self.use_header = use_header
        self.baud = 8000 if protocol == "moyu" else 1200
        self.set_sample_rate(sample_rate)
        self.state = StackmatState()
        self._reset_bits()

    def set_sample_rate(self, sr: int):
        self.sample_rate = sr
        self.spb = sr / self.baud                    # campioni per bit
        self.lag = max(1, math.ceil(self.spb / 6))
        self.agc_factor = 0.001 / self.spb
        self.last_power = None          # inizializzata dal primo blocco
        self.history = np.zeros(self.lag, dtype=np.float64)
        self.last_sgn = 0
        self.run_len = 0.0
        self.distortion = 1.0

    def _reset_bits(self):
        self.bit_buffer: list[int] = []
        self.byte_buffer: list[int] = []
        self.idle_val = 0
        self.last_bit = 0
        self.last_bit_length = 0
        self.no_state_length = 0
        self._out: list[StackmatState] = []

    # -- audio -> bit -------------------------------------------------------------
    def process(self, samples: np.ndarray) -> list[StackmatState]:
        """Elabora un blocco di campioni float (mono) e restituisce i nuovi stati."""
        self._out = []
        x = np.asarray(samples, dtype=np.float64)
        if x.size == 0:
            return []
        # AGC come csTimer: potenza media esponenziale (aggiornata a blocchi da 256)
        out = np.empty_like(x)
        a = self.agc_factor
        for s in range(0, x.size, 256):
            blk = x[s:s + 256]
            p = float(np.mean(blk * blk))
            if self.last_power is None:
                self.last_power = max(1e-4, p)
            k = 1.0 - (1.0 - a) ** blk.size
            self.last_power = max(1e-4, self.last_power + (p - self.last_power) * k)
            out[s:s + 256] = blk / math.sqrt(self.last_power)
        x = out
        # d[n] = x[n - lag] - x[n]
        ext = np.concatenate([self.history, x])
        prev = ext[:x.size]
        d = prev - x
        self.history = ext[-self.lag:]
        # candidati: discesa (da livello alto) e salita (da livello basso)
        fall = np.nonzero((d > self.THRESHOLD_EDGE) & (np.abs(x - 1.0) - 1.0 > self.THRESHOLD_SCHM))[0]
        rise = np.nonzero((-d > self.THRESHOLD_EDGE) & (np.abs(x + 1.0) - 1.0 > self.THRESHOLD_SCHM))[0]
        cands = np.union1d(fall, rise)
        fall_set = set(fall.tolist())
        rise_set = set(rise.tolist())
        pos = 0                      # indice del campione già contato in run_len
        spb = self.spb
        for i in cands.tolist():
            is_fall = i in fall_set
            is_rise = i in rise_set
            run = self.run_len + (i - pos)
            if (self.last_sgn == 1 and is_fall) or (self.last_sgn == 0 and is_rise):
                if run > spb * 0.6:
                    for _ in range(int(round(run / spb))):
                        self._bit(self.last_sgn)
                    self.last_sgn ^= 1
                    self.run_len = 0.0
                    pos = i
                    continue
            # nessun fronte valido: i campioni restano nel livello corrente
        self.run_len += x.size - pos
        # livello costante lungo: emette i bit via via (serve a riconoscere il riposo)
        while self.run_len > spb * 2:
            self._bit(self.last_sgn)
            self.run_len -= spb
        # statistica del disturbo (solo indicativa)
        lvl = 1.0 if self.last_sgn else -1.0
        if self.last_bit_length < 10:
            self.distortion = 0.95 * self.distortion + 0.05 * float(np.mean((x - lvl) ** 2))
        elif self.last_bit_length > 100:
            self.distortion = 1.0
        return self._out

    # -- bit -> byte -----------------------------------------------------------------
    def _bit(self, bit: int):
        if self.protocol == "moyu":
            self._bit_moyu(bit)
            return
        self.bit_buffer.append(bit)
        if bit != self.last_bit:
            self.last_bit = bit
            self.last_bit_length = 1
        else:
            self.last_bit_length += 1
        self.no_state_length += 1
        if self.last_bit_length > 10:          # riposo
            self.idle_val = bit
            self.bit_buffer = []
            self.byte_buffer = []
            if self.last_bit_length > 100 and self.state.on:
                self._set_off()
            elif self.no_state_length > 700:
                self.no_state_length = 100
                self._emit_same()
        elif len(self.bit_buffer) == 10:
            if self.bit_buffer[0] == self.idle_val or self.bit_buffer[9] != self.idle_val:
                self.bit_buffer = self.bit_buffer[1:]
            else:
                val = 0
                for k in range(8, 0, -1):
                    val = (val << 1) | (1 if self.bit_buffer[k] == self.idle_val else 0)
                self.byte_buffer.append(val)
                self._decode()
                self.bit_buffer = []

    def _decode(self):
        buf = self.byte_buffer
        if len(buf) not in (9, 10):
            return
        head = chr(buf[0])
        if head not in HEADS:
            return
        digits = buf[1:len(buf) - 3]
        if not all(48 <= b <= 57 for b in digits):
            return
        checksum = 64 + sum(b - 48 for b in digits)
        if checksum != buf[-3]:
            return
        dg = [b - 48 for b in digits]
        ms = dg[0] * 60000 + (dg[1] * 10 + dg[2]) * 1000
        if len(buf) == 10:
            ms += dg[3] * 100 + dg[4] * 10 + dg[5]
        else:
            ms += dg[3] * 100 + dg[4] * 10
        self._push(head, ms, 10 if len(buf) == 9 else 1)

    def _bit_moyu(self, bit: int):
        if self.last_bit != self.idle_val and self.last_bit_length == 1:
            self.bit_buffer.append(bit)
            if len(self.bit_buffer) == 24:
                t = 0
                for i in range(5, -1, -1):
                    t *= 10
                    for j in range(4):
                        t += self.bit_buffer[i * 4 + j] << j
                self.bit_buffer = []
                self._push("S", t, 1)
        if bit != self.last_bit:
            self.last_bit = bit
            self.last_bit_length = 1
        else:
            self.last_bit_length += 1
        if self.last_bit_length > 10:
            self.idle_val = bit
            self.bit_buffer = []
            if self.last_bit_length > 1000 and self.state.on:
                self._set_off()
            elif self.last_bit_length > 4000:
                self.last_bit_length = 1000
                self._emit_same()

    # -- stati ---------------------------------------------------------------------------
    def _push(self, head: str, ms: int, unit: int):
        old = self.state
        if not self.use_header:
            head = "S"
        if unit == old.unit:
            inc = ms > old.time_ms
        else:
            inc = ms // 10 > old.time_ms // 10
        st = StackmatState(
            on=True, time_ms=ms, unit=unit, head=head,
            green=head == "A",
            left=head in "LAC", right=head in "RAC",
            running=(head != "S" or old.head == "S") and (head == " " or inc),
            noise=min(1.0, self.distortion),
        )
        self.state = st
        self.no_state_length = 0
        self._out.append(st)

    def _set_off(self):
        st = StackmatState(on=False, time_ms=self.state.time_ms, unit=self.state.unit,
                           head=self.state.head, noise=min(1.0, self.distortion))
        self.state = st
        self._out.append(st)

    def _emit_same(self):
        st = StackmatState(**{**self.state.__dict__, "noise": min(1.0, self.distortion),
                              "stamp": time.perf_counter()})
        self.state = st
        self._out.append(st)


# ---------------------------------------------------------------------------------
# Sintesi di un segnale Stackmat (usata dai test e dalla funzione di prova)
# ---------------------------------------------------------------------------------
def encode_packet(head: str, ms: int, ms_digits: bool = False) -> bytes:
    m, rest = divmod(ms, 60000)
    s, frac = divmod(rest, 1000)
    digits = [m % 10, s // 10, s % 10]
    if ms_digits:
        digits += [frac // 100, frac // 10 % 10, frac % 10]
    else:
        digits += [frac // 100, frac // 10 % 10]
    body = bytes([ord(head)] + [48 + d for d in digits])
    return body + bytes([64 + sum(digits)]) + b"\n\r"


def synthesize(packets: list[bytes], sample_rate: int, gap_bits: int = 20,
               polarity: int = 1, baud: int = 1200) -> np.ndarray:
    bits: list[int] = [1] * 40
    for p in packets:
        for b in p:
            bits.append(0)
            bits.extend((b >> k) & 1 for k in range(8))
            bits.append(1)
        bits.extend([1] * gap_bits)
    spb = sample_rate / baud
    n = int(len(bits) * spb)
    idx = np.minimum((np.arange(n) / spb).astype(np.int64), len(bits) - 1)
    lv = np.array(bits, dtype=np.float64)[idx] * 2 - 1
    return lv * polarity
