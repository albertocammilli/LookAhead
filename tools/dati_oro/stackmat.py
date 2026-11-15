"""Dati d'oro dello Stackmat: segnali audio e stati letti dal decoder dell'app Python.

I segnali stanno in `stackmat.bin` (campioni a 16 bit, uno dopo l'altro), come arrivano da una
scheda audio; `stackmat.json` dice dove comincia ognuno e quali stati deve dare.
"""
import os

import numpy as np

from .base import OUT, write

from cstimerpro.stackmat import StackmatDecoder, encode_packet, synthesize  # noqa: E402

SEQ = [("I", 0)] * 3 + [("A", 0)] * 2 + [(" ", t) for t in range(0, 2000, 107)]
SHORT = [("I", 0)] * 2 + [("A", 0)] * 2 + [(" ", t) for t in range(0, 600, 107)] + [("S", 612)] * 3


def spiky(sig, rng, jumps=6, sample_rate=48000):
    """Come `spiky` di tests/test_core.py: solo un picco a ogni fronte, ampiezza che sale e
    scende di 5 volte in 20 ms, rumore e ronzio a 50 Hz."""
    d = np.diff(sig, prepend=sig[0]) / 2
    d = d + 0.5 * np.roll(d, 1)
    t = np.arange(d.size) / sample_rate
    gain = np.ones(d.size)
    g = 1.0
    for at in np.sort(rng.uniform(0, t[-1], jumps)):
        new = 6.0 - g
        gain = np.where(t >= at, g + (new - g) * np.clip((t - at) / 0.02, 0, 1), gain)
        g = new
    return (d * gain * 0.004 + rng.normal(0, 0.0003, d.size)
            + 0.02 * np.sin(2 * np.pi * 50 * t + rng.uniform(0, 6)))


def droop(sig, sample_rate, cutoff_hz):
    """Onda quadra dopo il condensatore: ogni livello scivola verso lo zero."""
    alpha = 1.0 / (1.0 + 2 * np.pi * cutoff_hz / sample_rate)
    out = np.zeros(sig.size)
    prev_in, prev_out = sig[0], 0.0
    for i, x in enumerate(sig.tolist()):
        prev_out = alpha * (prev_out + x - prev_in)
        prev_in = x
        out[i] = prev_out
    return out


def moyu_signal(times, sample_rate, gap_bits=40, polarity=1):
    """Protocollo MoYu: 24 bit (6 cifre BCD dalla meno significativa), ognuno tra un bit di
    partenza e uno di riposo, a 8000 baud."""
    bits = [1] * 60
    for t in times:
        digits = [t // 10 ** i % 10 for i in range(6)]
        for d in digits:
            for j in range(4):
                bits += [0, (d >> j) & 1, 1]
        bits += [1] * gap_bits
    spb = sample_rate / 8000
    n = int(len(bits) * spb)
    idx = np.minimum((np.arange(n) / spb).astype(np.int64), len(bits) - 1)
    return (np.array(bits, dtype=np.float64)[idx] * 2 - 1) * polarity


def spikes(sig):
    """Solo un picco di due campioni a ogni fronte, senza rumore."""
    d = np.diff(sig, prepend=sig[0]) / 2
    return d + 0.5 * np.roll(d, 1)


def glitch(sig, places, sample_rate=48000):
    """Aggiunge picchi finti: `places` = (posizione in bit dall'inizio, segno)."""
    out = sig.copy()
    spb = sample_rate / 1200
    for at, sign in places:
        j = int(round(at * spb))
        out[j] += sign
        out[j + 1] += 0.5 * sign
    return out


def synth_gaps(packs, gaps, sample_rate=48000):
    """Onda quadra con le pause tra i pacchetti date in campioni."""
    spb = sample_rate // 1200
    levels = [1.0] * (40 * spb)
    for p, gap in zip(packs, gaps):
        for b in p:
            for bit in [0] + [(b >> k) & 1 for k in range(8)] + [1]:
                levels += [bit * 2.0 - 1.0] * spb
        levels += [1.0] * gap
    return np.array(levels)


def packets(seq, ms_digits=False):
    return [encode_packet(h, t, ms_digits) for h, t in seq]


def scenarios():
    rng = np.random.default_rng(5001)
    out = []

    def add(name, sig, sample_rate=48000, block=1024, protocol="stackmat", use_header=True):
        out.append({"name": name, "signal": sig, "sample_rate": sample_rate, "block": block, "protocol": protocol,
                    "use_header": use_header})

    stop = SHORT
    for sr in (48000, 44100, 22050, 16000, 96000):
        for pol in (1, -1):
            add(f"quadra {sr} {pol:+d}", synthesize(packets(stop), sr, polarity=pol) * 0.2, sr, 1024 if pol > 0 else 333)
    add("quadra millesimi", synthesize(packets(stop, True), 48000, gap_bits=30) * 0.05, block=480)
    add("quadra un campione alla volta", synthesize(packets(stop[:6]), 16000) * 0.1, 16000, block=1)
    add("quadra blocco unico", synthesize(packets(stop), 44100) * 0.3, 44100, block=10 ** 9)
    for cutoff in (80, 700):
        add(f"condensatore {cutoff} Hz", droop(synthesize(packets(stop), 48000, gap_bits=25, polarity=-1), 48000, cutoff) * 0.1)
    for ms_digits in (False, True):
        seq = SEQ + [("I", 2345)] * 4
        for seed, pol in ((0, 1), (1, -1)):
            sig = spiky(synthesize(packets(seq, ms_digits), 48000, gap_bits=30, polarity=pol), np.random.default_rng(seed))
            add(f"picchi {'millesimi' if ms_digits else 'centesimi'} seme {seed}", sig, block=480)
    sig = spiky(synthesize(packets(stop), 44100, gap_bits=30), np.random.default_rng(7), jumps=3, sample_rate=44100)
    add("picchi 44100", sig, 44100, block=441)
    hands = ([("I", 0)] * 3 + [("A", 0)] + [("I", 0)] * 2 + [("C", 0)] * 3 + [("A", 0)] * 3
             + [(" ", 100), (" ", 207), ("C", 300), ("I", 300), ("I", 300), ("L", 300), ("L", 300), ("R", 300),
                ("R", 300), ("R", 300), ("S", 300)])
    add("mani", synthesize(packets(hands), 48000, gap_bits=30) * 0.05)
    lost = np.concatenate([synthesize([encode_packet("S", 0)] * 3, 48000, gap_bits=30), np.zeros(int(1.5 * 48000)),
                           synthesize([encode_packet("S", 5230)] * 4, 48000, gap_bits=30)]) * 0.05
    add("segnale perso senza intestazione", lost, use_header=False)
    add("segnale perso con intestazione", lost)
    growing = [("S", t) for t in (0, 0, 120, 240, 240, 240, 360, 359, 1000)]
    add("senza intestazione", synthesize(packets(growing), 48000, gap_bits=30) * 0.05, use_header=False)
    mixed = [encode_packet(" ", 1230), encode_packet(" ", 1340), encode_packet(" ", 1345, True), encode_packet(" ", 1349, True),
             encode_packet(" ", 1350), encode_packet(" ", 1460), encode_packet(" ", 1465, True), encode_packet(" ", 1460)]
    add("centesimi e millesimi senza intestazione", synthesize(mixed, 48000, gap_bits=30) * 0.05, use_header=False)
    # pacchetti rovinati: checksum sbagliato, intestazione sconosciuta, cifra che non è una cifra
    bad = [encode_packet("S", 1000), b"S01000B\n\r", b"X01000A\n\r", b"S0a000A\n\r", encode_packet("S", 59990),
           encode_packet("S", 599990), encode_packet("I", 0)]
    add("pacchetti rovinati", synthesize(bad, 48000, gap_bits=30) * 0.05)
    add("pacchetti attaccati", synthesize(packets(stop), 48000, gap_bits=0) * 0.05)
    add("pausa di 11 bit", synthesize(packets(stop), 48000, gap_bits=11) * 0.05)
    # disturbi: un picco in più tra due fronti veri, grande quanto loro. Pacchetto i: comincia al
    # bit 40 + 120 i; 'I' = start, 1, 0, 0, 1...: il livello è basso dal bit 2 al bit 4
    calm = [("I", 0)] * 8
    add("picco fuori dalla griglia", glitch(spikes(synthesize(packets(calm), 48000, gap_bits=30)),
                                            [(40 + 120 * 3 + 3.35, 1), (40 + 120 * 5 + 3.2, 1)]) * 0.05)
    # nella pausa, 10,4 bit dopo l'ultimo fronte (l'inizio del bit di stop, il bit 89 del pacchetto)
    add("picco nella pausa", glitch(spikes(synthesize(packets(calm), 48000, gap_bits=30)),
                                    [(40 + 120 * 3 + 89 + 10.4, -1), (40 + 120 * 5 + 89 + 12.5, -1)]) * 0.05)
    # tra un pacchetto e l'altro 10 bit e mezzo esatti dall'ultimo fronte (poi 11,5 e 12,5)
    for half_bits in (9.5, 10.5, 11.5):
        add(f"pausa di {half_bits + 1:g} bit dal fronte".replace(".", ","),
            synth_gaps(packets(calm[:6]), [int(half_bits * 40)] * 6) * 0.05)
    add("solo rumore", rng.normal(0, 0.01, 30000))
    add("silenzio", np.zeros(20000))
    add("troppo corto", synthesize(packets(stop[:1]), 48000)[:300] * 0.05)
    for pol in (1, -1):
        add(f"moyu {pol:+d}", moyu_signal([0, 0, 1234, 1250, 123456, 999999, 999999], 48000, polarity=pol) * 0.1,
            protocol="moyu", block=512)
    add("moyu con riposo lungo", np.concatenate([moyu_signal([4200, 4200], 48000), np.ones(60000)]) * 0.1,
        protocol="moyu", block=2048)
    add("moyu con il segnale Stackmat", synthesize(packets(stop[:6]), 48000) * 0.1, protocol="moyu")
    return out


def export():
    blob = bytearray()
    cases = []
    for sc in scenarios():
        samples = np.clip(np.round(sc["signal"] * 32768.0), -32768, 32767).astype("<i2")
        x = samples.astype(np.float32) / np.float32(32768.0)        # come l'ingresso audio dell'app
        sr, block = sc["sample_rate"], sc["block"]
        dec = StackmatDecoder(sr, sc["protocol"], sc["use_header"])
        states = []
        for s in range(0, x.size, block):
            states += dec.process(x[s:s + block], now=min(s + block, x.size) / sr)
        cases.append({
            "name": sc["name"], "sample_rate": sr, "block": min(block, 10 ** 9), "protocol": sc["protocol"],
            "use_header": sc["use_header"], "offset": len(blob) // 2, "samples": int(samples.size),
            "states": [{"on": st.on, "time_ms": st.time_ms, "unit": st.unit, "head": st.head, "running": st.running,
                        "green": st.green, "left": st.left, "right": st.right, "noise": float(st.noise),
                        "stamp": float(st.stamp)} for st in states],
        })
        blob += samples.tobytes()
    with open(os.path.join(OUT, "stackmat.bin"), "wb") as f:
        f.write(blob)
    print(f"stackmat.bin: {len(blob) / 1024:.0f} KB, {sum(len(c['states']) for c in cases)} stati in {len(cases)} segnali")
    write("stackmat.json", cases)
