"""Cattura audio (QtMultimedia) e decodifica Stackmat in tempo reale.

La cattura gira in un processo separato (multiprocessing spawn, come il
generatore di scramble): aprire il dispositivo audio richiede da 0,1 a oltre
1 secondo e QtMultimedia tiene il GIL di Python per tutto quel tempo, quindi
nemmeno un thread eviterebbe il blocco della finestra. In un processo a parte
la finestra resta libera e la lettura dei campioni continua anche mentre
l'interfaccia è occupata.

Protocollo (tuple sulle code):
  comandi: ("start", dispositivo, protocollo, usa_intestazione, canale), ("stop",), ("quit",)
  uscita : ("state", StackmatState), ("level", 0..1), ("status", codice, testo), ("active", bool)
"""

from __future__ import annotations

from cstimerpro.i18n import tr

import multiprocessing as mp
import queue

import numpy as np
from PyQt6.QtCore import QObject, QTimer, pyqtSignal
from PyQt6.QtMultimedia import QAudioDevice, QAudioFormat, QAudioSource, QMediaDevices

from ..stackmat import StackmatDecoder, StackmatState
from .queue_reader import QueueReader

# colore del pallino di stato (finestra principale e impostazioni)
STACKMAT_STATUS_COLORS = {"ok": "#34e89e", "nosignal": "#ffb547", "error": "#ff5470", "nodevice": "#ff5470",
                          "off": "#6b7280"}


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


class _AudioWorker(QObject):
    """Sorgente audio e decoder (nel processo dell'audio)."""
    state = pyqtSignal(object)          # StackmatState
    level = pyqtSignal(float)           # livello del segnale 0..1
    status = pyqtSignal(str, str)       # (codice, testo) codice: off | nodevice | nosignal | ok | error
    active = pyqtSignal(bool)           # ascolto in corso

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
        self._last_status = None
        self._dev_name = ""

    def _set_status(self, code: str, text: str):
        if (code, text) != self._last_status:
            self._last_status = (code, text)
            self._code = code
            self.status.emit(code, text)

    def start(self, dev_id: str, protocol: str, use_header: bool, channel: int):
        self._close()
        dev = find_device(dev_id)
        if dev.isNull():
            self._set_status("nodevice", tr('Nessun dispositivo di ingresso audio'))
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
            self._set_status("error", tr('Impossibile aprire il dispositivo audio'))
            self.source = None
            return
        self.io.readyRead.connect(self._read)
        self.running = True
        self.active.emit(True)
        self._got_data = False
        self.last_state = StackmatState()
        self._dev_name = dev.description()
        self._set_status("nosignal", tr('In ascolto su “{0}” - nessun segnale', f'{self._dev_name}'))
        self._level_timer.start(100)
        self._watch.start(1500)

    def _close(self):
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
        if self.running:
            self.active.emit(False)
        self.running = False

    def stop(self):
        self._close()
        self._set_status("off", tr('Stackmat non attivo'))

    def _read(self):
        if self.io is None or self.decoder is None:
            return
        data = bytes(self.io.readAll())
        if not data:
            return
        self._got_data = True
        if self._code == "error":
            if self.last_state.on:
                self._set_status("ok", tr('Timer collegato'))
            else:
                self._set_status("nosignal", tr('In ascolto su “{0}” - nessun segnale', f'{self._dev_name}'))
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
                self._set_status("ok", tr('Timer collegato'))
            elif not st.on and was_on:
                self._set_status("nosignal", tr('Segnale perso - timer spento o scollegato?'))
            self.state.emit(st)

    def _emit_level(self):
        self.level.emit(min(1.0, self._peak))
        self._peak *= 0.5

    def _watchdog(self):
        if self.running and not self._got_data:
            self._set_status("error", tr('Nessun dato dal microfono: controlla i permessi di Windows (Privacy > Microfono) e il dispositivo scelto'))
        self._got_data = False


def audio_process_main(commands, output):
    """Processo dell'audio: una QCoreApplication senza finestre che esegue i comandi."""
    from PyQt6.QtCore import QCoreApplication
    app = QCoreApplication([])
    worker = _AudioWorker()
    worker.state.connect(lambda st: output.put(("state", st)))
    worker.level.connect(lambda v: output.put(("level", v)))
    worker.status.connect(lambda code, text: output.put(("status", code, text)))
    worker.active.connect(lambda on: output.put(("active", on)))
    parent = mp.parent_process()

    def poll():
        if parent is not None and not parent.is_alive():
            # la finestra si è chiusa male: si libera il microfono e si esce
            worker.stop()
            app.quit()
            return
        while True:
            try:
                msg = commands.get_nowait()
            except queue.Empty:
                return
            if msg[0] == "start":
                worker.start(*msg[1:])
            elif msg[0] == "stop":
                worker.stop()
            elif msg[0] == "quit":
                worker.stop()
                app.quit()
                return

    timer = QTimer(interval=15, timeout=poll)
    timer.start()
    app.exec()


class StackmatInput(QObject):
    """Ingresso Stackmat per la finestra: comandi e stati passano dal processo dell'audio."""
    state = pyqtSignal(object)          # StackmatState
    level = pyqtSignal(float)           # livello del segnale 0..1
    status = pyqtSignal(str, str)       # (codice, testo) codice: off | nodevice | nosignal | ok | error

    def __init__(self, parent=None):
        super().__init__(parent)
        self.running = False
        self._proc = None
        self._commands = None
        self._output = None
        self._reader: QueueReader | None = None

    def _ensure_process(self) -> bool:
        if self._proc is not None and self._proc.is_alive():
            return True
        ctx = mp.get_context("spawn")
        self._commands, self._output = ctx.Queue(), ctx.Queue()
        self._proc = ctx.Process(target=audio_process_main, args=(self._commands, self._output),
                                 daemon=True, name="stackmat-audio")
        try:
            self._proc.start()
        except Exception as e:          # noqa: BLE001 - l'errore va mostrato, non fatto esplodere
            self._proc = None
            self.status.emit("error", tr("Impossibile avviare l'ingresso audio: {0}", f'{e}'))
            return False
        # stati e livello arrivano con un segnale appena il processo li manda
        self._reader = QueueReader(self._output, self._proc, self)
        self._reader.received.connect(self._on_message)
        self._reader.died.connect(self._on_died)
        self._reader.start()
        return True

    def start(self, dev_id: str, protocol: str, use_header: bool, channel: int):
        """Apre il dispositivo nel processo dell'audio: la finestra non aspetta."""
        if self._ensure_process():
            self.status.emit("nosignal", tr("Avvio dell'ingresso audio..."))
            self._commands.put(("start", dev_id, protocol, bool(use_header), int(channel)))

    def stop(self):
        self.running = False
        if self._proc is not None and self._proc.is_alive():
            self._commands.put(("stop",))
        else:
            self.status.emit("off", tr('Stackmat non attivo'))

    def _on_message(self, msg):
        kind = msg[0]
        if kind == "state":
            self.state.emit(msg[1])
        elif kind == "level":
            self.level.emit(msg[1])
        elif kind == "status":
            self.status.emit(msg[1], msg[2])
        elif kind == "active":
            self.running = msg[1]

    def _on_died(self):
        self._proc = None
        if self.running:
            self.running = False
            self.status.emit("error", tr("L'ingresso audio si è chiuso: riseleziona Stackmat"))

    def shutdown(self):
        """Chiusura dell'app: ferma la cattura e il processo dell'audio."""
        if self._reader is not None:
            self._reader.stop()
            self._reader = None
        if self._proc is not None:
            try:
                self._commands.put(("quit",))
                self._proc.join(1.5)
            except Exception:           # noqa: BLE001
                pass
            if self._proc.is_alive():
                self._proc.terminate()
                self._proc.join(1.0)
            self._proc = None
        self.running = False
