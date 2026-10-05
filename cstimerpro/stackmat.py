"""Decodifica del segnale dei timer Stackmat (SpeedStacks, QiYi...) dall'audio.

Protocollo (lo stesso gestito da csTimer, src/js/hardware/stackmat.js):
- linea seriale a 1200 baud, 8 bit di dati LSB-first, 1 bit di start e 1 di
  stop; il livello di riposo ("mark") vale 1. La polarità sul jack cambia da
  timer a timer: viene rilevata da sola osservando il livello di riposo.
- pacchetto da 9 byte (Gen2/Gen3, QiYi: centesimi) o 10 byte (Gen4/Gen5:
  millesimi): stato, cifre del tempo (M SS cc[c]), checksum = 64 + somma
  delle cifre, '\\n', '\\r'.
- stato: 'I' azzerato, 'A' pronto (luce verde), ' ' in corsa, 'S' fermo,
  'L'/'R' una mano sul sensore, 'C' entrambe le mani. Alcuni timer, fermati,
  mandano 'I' con il tempo invece di 'S', e non mandano mai lo stato delle mani.
  L'intestazione non è coperta dal checksum (solo le cifre) e un bit sbagliato
  basta a trasformare 'I' in 'A' o 'S' in 'C'/'R': le mani valgono dal secondo
  pacchetto uguale di fila.

È supportato anche il protocollo "MoYu timer" di csTimer (8000 baud,
24 bit con 6 cifre BCD).

L'ingresso audio passa sempre da un condensatore di disaccoppiamento: secondo
l'adattatore arriva un'onda quadra che "scivola" verso lo zero oppure solo un
picco breve a ogni fronte (positivo in salita, negativo in discesa). Si
riconoscono quindi le transizioni, non i livelli: il segnale dei fronti è il
campione meno la media dei precedenti (alto sia su un gradino sia su un picco,
senza il picco opposto che lascerebbe una semplice differenza).
L'ampiezza cambia anche di 5 volte dentro un pacchetto quando le mani toccano
o lasciano i sensori, e con le mani appoggiate il rumore arriva a un terzo dei
picchi veri: la soglia segue l'ampiezza locale (qualche bit prima e dopo, con
pochi millisecondi di ritardo) e quella dei pacchetti appena passati; un
fronte deve essere il picco più alto del suo intorno e, dentro un byte, cadere
sulla griglia dei bit. Il segnale è perso dopo `OFF_AFTER_S` senza pacchetti.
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
    stamp: float = field(default_factory=time.perf_counter)  # fine del pacchetto (perf_counter)


class StackmatDecoder:
    REL_LOCAL = 0.45        # soglia: frazione dell'ampiezza locale dei fronti...
    REL_HOLD = 0.2          # ...e di quella dei pacchetti appena passati (rumore tra i pacchetti)
    NOISE_FLOOR = 6.0       # ...e mai sotto 6 volte il rumore tipico (mediana)
    LOCAL_BITS = 6          # ampiezza locale: ±6 bit
    HOLD_S = 0.04           # ampiezza recente: ultimi 40 ms
    PEAK_BITS = 0.4         # un fronte è il picco più alto entro ±0,4 bit
    GRID_TOL = 0.25         # dentro un byte i fronti cadono a un numero intero di bit (±0,25)
    OFF_AFTER_S = 1.0       # segnale perso dopo 1 s senza pacchetti validi

    def __init__(self, sample_rate: int, protocol: str = "stackmat", use_header: bool = True):
        self.protocol = protocol
        self.use_header = use_header
        self.baud = 8000 if protocol == "moyu" else 1200
        self.state = StackmatState()
        self._reset_bits()
        self.set_sample_rate(sample_rate)

    def set_sample_rate(self, sr: int):
        self.sample_rate = sr
        self.spb = sr / self.baud                    # campioni per bit
        self.lag = max(1, math.ceil(self.spb / 6))
        self.sub = max(2, int(round(self.spb / 2)))                  # sottoblocchi dell'ampiezza
        self.half = max(2, int(round(self.LOCAL_BITS * self.spb / self.sub)))
        self.hold = max(4, int(round(self.HOLD_S * sr / self.sub)))
        self.peak = max(1, int(round(self.spb * self.PEAK_BITS)))
        self._ahead = self.peak + (self.half + 2) * self.sub         # ritardo: ~5 ms a 1200 baud
        self._back = self.lag + self.peak + (self.hold + 2) * self.sub
        self._buf = np.zeros(0)
        self._buf_start = 0             # indice assoluto del primo campione di _buf
        self._done = 0                  # campioni già esaminati (indice assoluto)
        self.last_sgn = 0               # livello attuale
        self._last_edge = 0             # indice assoluto dell'ultimo fronte
        self._emitted = 0               # bit del livello attuale già emessi
        self._last_packet = 0
        self._bit_end = 0.0             # indice assoluto della fine del bit in uscita
        self._end = 0                   # indice assoluto dopo l'ultimo campione ricevuto...
        self._now = 0.0                 # ...e il suo istante: da qui l'istante di ogni pacchetto
        self.distortion = 1.0

    def _reset_bits(self):
        self._prev_raw = "I"            # intestazione dell'ultimo pacchetto, così come è arrivata
        self.bit_buffer: list[int] = []
        self.byte_buffer: list[int] = []
        self.idle_val = 0
        self.last_bit = 0
        self.last_bit_length = 0
        self._out: list[StackmatState] = []

    # -- audio -> bit -------------------------------------------------------------
    def process(self, samples: np.ndarray, now: float | None = None) -> list[StackmatState]:
        """Elabora un blocco di campioni float (mono) e restituisce i nuovi stati. `now` è
        l'istante dell'ultimo campione (predefinito: adesso): `stamp` di ogni pacchetto si
        conta all'indietro in campioni, quindi non risente di blocchi arrivati in ritardo."""
        self._out = []
        x = np.asarray(samples, dtype=np.float64)
        if x.size == 0:
            return []
        buf = np.concatenate([self._buf, x])
        start = self._buf_start
        end = start + buf.size
        self._end, self._now = end, time.perf_counter() if now is None else now
        lo = max(self._done, start + self.lag + self.peak)
        hi = end - self._ahead
        if hi > lo:
            self._edges(buf, start, lo, hi)
            self._done = hi
            keep = end - (hi - self._back)
            if keep < buf.size:
                buf = buf[-keep:]
                start = end - keep
        self._buf, self._buf_start = buf, start
        if (self.protocol != "moyu" and self.state.on
                and self._done - self._last_packet > self.OFF_AFTER_S * self.sample_rate):
            self._set_off()
        return self._out

    def _edges(self, buf: np.ndarray, start: int, lo: int, hi: int):
        """Trova i fronti tra gli indici assoluti lo e hi e ne ricava i bit."""
        lag, sub, half, hold, peak = self.lag, self.sub, self.half, self.hold, self.peak
        csum = np.concatenate([[0.0], np.cumsum(buf)])
        e = np.zeros(buf.size)
        e[lag:] = buf[lag:] - (csum[lag:-1] - csum[:-lag - 1]) / lag
        a = np.abs(e)
        # massimo di ogni sottoblocco (allineati agli indici assoluti)
        off = -(-start // sub) * sub - start
        nsb = (a.size - off) // sub
        sbm = a[off:off + nsb * sub].reshape(nsb, sub).max(axis=1)
        # ampiezza locale (il 2° massimo entro ±half: un click isolato non conta)
        # e recente (il 3° massimo degli ultimi `hold` sottoblocchi)
        win = np.lib.stride_tricks.sliding_window_view
        padded = np.concatenate([np.zeros(half), sbm, np.zeros(half)])
        local = np.partition(win(padded, 2 * half + 1), -2, axis=1)[:, -2]
        padded = np.concatenate([np.zeros(hold - 1), sbm])
        recent = np.partition(win(padded, hold), -3, axis=1)[:, -3]
        level = np.maximum(self.REL_LOCAL * local, self.REL_HOLD * recent)
        j0, j1 = lo - start, hi - start
        floor = max(1e-4, self.NOISE_FLOOR * float(np.median(a[max(0, j0 - half * sub):j1 + half * sub])))
        sb = np.clip((np.arange(j0, j1) - off) // sub, 0, level.size - 1)
        thr = np.maximum(level[sb], floor)
        seg = a[j0:j1]
        top = win(a[j0 - peak:j1 + peak], 2 * peak + 1).max(axis=1)
        cand = np.nonzero((seg >= thr) & (seg >= top))[0]
        self.distortion = min(1.0, floor / max(float(thr.max()), 1e-12))
        spb = self.spb
        for c in cand.tolist():
            j = j0 + c
            lvl = 1 if e[j] > 0 else 0
            if lvl == self.last_sgn:            # nessun cambio di livello: rumore
                continue
            nbits = (start + j - self._last_edge) / spb
            if nbits < 0.6:
                continue
            if nbits < 9.5 and abs(nbits - round(nbits)) > self.GRID_TOL:
                continue                        # fuori dalla griglia dei bit: rumore
            for k in range(self._emitted, int(round(nbits))):
                self._bit_end = self._last_edge + (k + 1) * spb
                self._bit(self.last_sgn)
            self.last_sgn = lvl
            self._last_edge = start + j
            self._emitted = 0
        # livello costante lungo: emette i bit via via (serve a riconoscere il riposo)
        while hi - self._last_edge - self._emitted * spb > spb * 2:
            self._bit_end = self._last_edge + (self._emitted + 1) * spb
            self._bit(self.last_sgn)
            self._emitted += 1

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
        if self.last_bit_length > 10:          # riposo
            self.idle_val = bit
            self.bit_buffer = []
            self.byte_buffer = []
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
    def _stamp(self) -> float:
        """Istante della fine del bit appena letto."""
        return self._now - (self._end - self._bit_end) / self.sample_rate

    def _push(self, head: str, ms: int, unit: int):
        old = self.state
        if not self.use_header:
            head = "S"
        # Le mani sui sensori durano molti pacchetti: L, R, C o A arrivata una volta sola è quasi
        # sempre un bit sbagliato (lampi rossi e verdi prima della solve). Fino alla conferma resta
        # l'intestazione di prima, e dopo una corsa il timer è fermo.
        raw = head
        if raw in "LRCA" and raw != self._prev_raw:
            head = old.head if old.head != " " else "S"
        self._prev_raw = raw
        # Senza intestazione conta il tempo che cresce, ma non dal primo pacchetto (anche dopo
        # un segnale perso): un tempo fermo riletto sembrerebbe cresciuto rispetto al vecchio.
        if not old.on:
            inc = False
        elif unit == old.unit:
            inc = ms > old.time_ms
        else:
            inc = ms // 10 > old.time_ms // 10
        # Con l'intestazione è in corsa solo ' ': il tempo fermo arriva con 'S' o, secondo il
        # timer, con 'I', già dal primo pacchetto.
        st = StackmatState(
            on=True, time_ms=ms, unit=unit, head=head,
            green=head == "A",
            left=head in "LAC", right=head in "RAC",
            running=head == " " if self.use_header and self.protocol != "moyu" else inc,
            noise=min(1.0, self.distortion), stamp=self._stamp(),
        )
        self.state = st
        self._last_packet = self._done
        self._out.append(st)

    def _set_off(self):
        st = StackmatState(on=False, time_ms=self.state.time_ms, unit=self.state.unit,
                           head=self.state.head, noise=min(1.0, self.distortion), stamp=self._now)
        self.state = st
        self._out.append(st)

    def _emit_same(self):
        st = StackmatState(**{**self.state.__dict__, "noise": min(1.0, self.distortion),
                              "stamp": self._stamp()})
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
