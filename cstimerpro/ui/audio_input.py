"""Cattura audio (QtMultimedia) e decodifica Stackmat in tempo reale."""

from __future__ import annotations

import numpy as np
from PyQt6.QtCore import QObject, QTimer, pyqtSignal
from PyQt6.QtMultimedia import QAudioDevice, QAudioFormat, QAudioSource, QMediaDevices

from ..stackmat import StackmatDecoder, StackmatState


def list_input_devices() -> list[tuple[str, str]]:
    """[(id esadecimale, descrizione)] dei dispositivi di ingresso audio."""
    out = []
    for d in QMediaDevices.audioInputs():
        out.append((bytes(d.id()).hex(), d.description()))
    return out


def find_device(dev_id: str) -> QAudioDevice:
    if dev_id:
        for d in QMediaDevices.audioInputs():
            if bytes(d.id()).hex() == dev_id:
                return d
    return QMediaDevices.defaultAudioInput()


class StackmatInput(QObject):
    state = pyqtSignal(object)          # StackmatState
    level = pyqtSignal(float)           # livello del segnale 0..1
    status = pyqtSignal(str, str)       # (codice, testo) codice: off | nodevice | nosignal | ok | error

    def __init__(self, parent=None):
        super().__init__(parent)
        self.source: QAudioSource | None = None
        self.io = None
        self.decoder: StackmatDecoder | None = None
        self.channels = 1
        self.channel = 0
        self.fmt: QAudioFormat | None = None
        self.last_state = StackmatState()
        self._peak = 0.0
        self._level_timer = QTimer(self)
        self._level_timer.timeout.connect(self._emit_level)
        self._watch = QTimer(self)
        self._watch.timeout.connect(self._watchdog)
        self._got_data = False
        self.running = False
        self._code = "off"

    def _set_status(self, code: str, text: str):
        if (code, text) != getattr(self, "_last_status", None):
            self._last_status = (code, text)
            self._code = code
            self.status.emit(code, text)

    def start(self, dev_id: str, protocol: str, use_header: bool, channel: int):
        self.stop()
        dev = find_device(dev_id)
        if dev.isNull():
            self._set_status("nodevice", "Nessun dispositivo di ingresso audio")
            return
        fmt = QAudioFormat()
        pref = dev.preferredFormat()
        rate = pref.sampleRate() if pref.sampleRate() > 0 else 48000
        fmt.setSampleRate(rate)
        fmt.setChannelCount(1)
        fmt.setSampleFormat(QAudioFormat.SampleFormat.Float)
        if not dev.isFormatSupported(fmt):
            fmt.setChannelCount(max(1, pref.channelCount()))
            if not dev.isFormatSupported(fmt):
                fmt.setSampleFormat(QAudioFormat.SampleFormat.Int16)
                if not dev.isFormatSupported(fmt):
                    fmt = pref
        self.fmt = fmt
        self.channels = max(1, fmt.channelCount())
        self.channel = min(channel, self.channels - 1)
        self.decoder = StackmatDecoder(fmt.sampleRate(), protocol, use_header)
        self.source = QAudioSource(dev, fmt, self)
        self.source.setBufferSize(int(fmt.sampleRate() * fmt.bytesPerFrame() * 0.05))
        self.io = self.source.start()
        if self.io is None:
            self._set_status("error", "Impossibile aprire il dispositivo audio")
            self.source = None
            return
        self.io.readyRead.connect(self._read)
        self.running = True
        self._got_data = False
        self.last_state = StackmatState()
        self._dev_name = dev.description()
        self._set_status("nosignal", f"In ascolto su “{self._dev_name}” - nessun segnale")
        self._level_timer.start(100)
        self._watch.start(1500)

    def stop(self):
        self._level_timer.stop()
        self._watch.stop()
        if self.source is not None:
            try:
                self.source.stop()
            except RuntimeError:
                pass
            self.source.deleteLater()
        self.source = None
        self.io = None
        self.running = False
        self._set_status("off", "Stackmat non attivo")

    def _read(self):
        if self.io is None or self.decoder is None:
            return
        data = bytes(self.io.readAll())
        if not data:
            return
        self._got_data = True
        if self._code == "error":
            if self.last_state.on:
                self._set_status("ok", "Timer collegato")
            else:
                self._set_status("nosignal", f"In ascolto su “{self._dev_name}” - nessun segnale")
        sf = self.fmt.sampleFormat()
        if sf == QAudioFormat.SampleFormat.Float:
            x = np.frombuffer(data, dtype=np.float32)
        elif sf == QAudioFormat.SampleFormat.Int16:
            x = np.frombuffer(data, dtype=np.int16).astype(np.float32) / 32768.0
        elif sf == QAudioFormat.SampleFormat.Int32:
            x = np.frombuffer(data, dtype=np.int32).astype(np.float32) / 2147483648.0
        else:
            x = (np.frombuffer(data, dtype=np.uint8).astype(np.float32) - 128.0) / 128.0
        if self.channels > 1:
            n = x.size // self.channels
            x = x[:n * self.channels].reshape(n, self.channels)[:, self.channel]
        if x.size:
            self._peak = max(self._peak, float(np.max(np.abs(x))))
        for st in self.decoder.process(x):
            was_on = self.last_state.on
            self.last_state = st
            if st.on and not was_on:
                self._set_status("ok", "Timer collegato")
            elif not st.on and was_on:
                self._set_status("nosignal", "Segnale perso - timer spento o scollegato?")
            self.state.emit(st)

    def _emit_level(self):
        self.level.emit(min(1.0, self._peak))
        self._peak *= 0.5

    def _watchdog(self):
        if self.running and not self._got_data:
            self._set_status("error", "Nessun dato dal microfono: controlla i permessi di Windows "
                                      "(Privacy > Microfono) e il dispositivo scelto")
        self._got_data = False
