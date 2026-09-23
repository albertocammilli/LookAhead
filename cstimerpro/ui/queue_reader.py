"""Lettura delle code dei processi figli (scramble, audio) senza timer di polling."""

from __future__ import annotations

import queue

from PyQt6.QtCore import QThread, pyqtSignal


class QueueReader(QThread):
    """Aspetta i messaggi di una coda di multiprocessing in un thread e li consegna con un
    segnale sul thread dell'interfaccia, appena arrivano: niente timer che controlla la coda
    decine di volte al secondo (anche durante la solve). Se il processo muore, `died`.
    Nessuna importazione di QtWidgets: il modulo va bene anche nei processi figli."""
    received = pyqtSignal(object)
    died = pyqtSignal()

    def __init__(self, messages, process, parent=None):
        super().__init__(parent)
        self._messages = messages
        self._process = process
        self._stopping = False

    def run(self):
        while not self._stopping:
            try:
                msg = self._messages.get(timeout=0.5)
            except queue.Empty:
                if not self._process.is_alive():
                    if not self._stopping:
                        self.died.emit()
                    return
                continue
            except (EOFError, OSError, ValueError):
                return
            if msg is None:                     # messo da stop(): sveglia subito il thread
                return
            if not self._stopping:
                self.received.emit(msg)

    def stop(self):
        """Ferma la lettura senza segnalare la chiusura del processo."""
        self._stopping = True
        try:
            self._messages.put(None)
        except (OSError, ValueError):
            pass
        self.wait(1500)
