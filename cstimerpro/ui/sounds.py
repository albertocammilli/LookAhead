"""Avvisi sonori dell'ispezione: beep generato una volta e voce di sistema."""

from __future__ import annotations

from cstimerpro.i18n import qt_locale_name

import math
import os
import struct
import wave

from PyQt6.QtCore import QObject, QUrl
from PyQt6.QtWidgets import QApplication

from ..paths import data_dir


class AlertSounds(QObject):
    """Beep e voce caricati alla prima richiesta (QtMultimedia e sintesi vocale costano)."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self._beep = None
        self._tts = None

    def beep(self):
        try:
            from PyQt6.QtMultimedia import QSoundEffect
            if self._beep is None:
                path = os.path.join(data_dir(), "beep.wav")
                if not os.path.exists(path):
                    write_beep(path)
                self._beep = QSoundEffect(self)
                self._beep.setSource(QUrl.fromLocalFile(path))
                self._beep.setVolume(0.6)
            self._beep.play()
        except Exception:                       # noqa: BLE001 - senza audio basta il beep di sistema
            QApplication.beep()

    def say(self, text: str):
        try:
            from PyQt6.QtCore import QLocale
            from PyQt6.QtTextToSpeech import QTextToSpeech
            if self._tts is None:
                self._tts = QTextToSpeech(self)
                self._tts.setLocale(QLocale(qt_locale_name()))
            self._tts.say(text)
        except Exception:                       # noqa: BLE001 - senza sintesi vocale, il beep
            self.beep()


def write_beep(path: str):
    rate = 44100
    n = int(rate * 0.14)
    frames = bytearray()
    for i in range(n):
        env = min(1.0, i / 300, (n - i) / 600)
        v = int(0.45 * env * 32767 * math.sin(2 * math.pi * 880 * i / rate))
        frames += struct.pack("<h", v)
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(bytes(frames))
