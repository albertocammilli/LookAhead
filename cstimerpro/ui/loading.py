"""Calcoli delle analisi in un thread, su copie dei dati, senza bloccare Qt."""

from __future__ import annotations

from cstimerpro.i18n import tr

import weakref
from concurrent.futures import ThreadPoolExecutor

from PyQt6 import sip
from PyQt6.QtCore import QObject, pyqtSignal
from PyQt6.QtGui import QColor, QPalette
from PyQt6.QtWidgets import QFrame, QHBoxLayout, QLabel, QScrollArea, QVBoxLayout, QWidget

from .. import analysis as A
from ..model import SessionView

POOL = ThreadPoolExecutor(max_workers=2, thread_name_prefix="analisi")


def snapshot(sessions, millis: bool) -> list[SessionView]:
    """Copie leggere delle sessioni (solo gli array): costa poco sul thread dell'interfaccia
    e il thread di analisi le legge mentre le sessioni vere continuano a cambiare."""
    return [SessionView.of(s, millis) for s in sessions]


def profile_data(sessions, millis):
    data = A.collect(sessions, millis)
    return data, {ev: A.pb_history(ed) for ev, ed in data.items() if ev != "all"}


class Skeleton(QWidget):
    def __init__(self, parent=None):
        super().__init__(parent)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(18, 18, 18, 18)
        lay.setSpacing(16)
        self.setAccessibleName(tr('Caricamento dei dati'))
        for height in (70, 40, 120, 260):
            row = QHBoxLayout()
            for _ in range(3 if height == 120 else 1):
                block = QFrame()
                block.setProperty("panel", True)
                block.setMinimumHeight(height)
                row.addWidget(block)
            lay.addLayout(row, 1 if height == 260 else 0)


class _Relay(QObject):
    """Riporta i risultati dei thread sul thread dell'interfaccia. Vive quanto l'app: i thread
    non emettono mai segnali su oggetti che nel frattempo potrebbero essere distrutti."""
    finished = pyqtSignal(object, object, object)       # riferimento al LatestJob, future, gestori


_relay: _Relay | None = None


def _dispatch(ref, future, handlers):
    job = ref()
    if job is not None and not sip.isdeleted(job):
        job._deliver(future, handlers)


def _get_relay() -> _Relay:
    global _relay
    if _relay is None:                  # creato alla prima richiesta, sul thread dell'interfaccia
        _relay = _Relay()
        _relay.finished.connect(_dispatch)
    return _relay


class LatestJob(QObject):
    """Calcolo in un thread di cui conta solo l'ultima richiesta: i risultati vecchi si
    scartano. Il risultato arriva sul thread dell'interfaccia con un segnale, appena pronto
    (niente timer che controllano di continuo). Con `overlay` uno scheletro copre la prima
    area a scorrimento di `owner` finché il calcolo non finisce."""

    def __init__(self, owner: QWidget, overlay: bool = False, background: str | None = None):
        super().__init__(owner)
        self.owner = owner
        self._future = None
        self._overlay = None
        if overlay:
            areas = owner.findChildren(QScrollArea)
            if areas:
                self._overlay = Skeleton(areas[0].viewport())
                self._overlay.setAutoFillBackground(True)
                if background:
                    pal = self._overlay.palette()
                    pal.setColor(QPalette.ColorRole.Window, QColor(background))
                    self._overlay.setPalette(pal)
                self._overlay.hide()

    def run(self, fn, callback, on_error=None):
        """`fn` nel thread; poi `callback(risultato)` o `on_error(eccezione)` qui."""
        self.cancel()
        future = POOL.submit(fn)
        self._future = future
        if self._overlay is not None:
            self._overlay.setGeometry(self._overlay.parentWidget().rect())
            self._overlay.show()
            self._overlay.raise_()

        relay, ref = _get_relay(), weakref.ref(self)
        future.add_done_callback(lambda f: relay.finished.emit(ref, f, (callback, on_error)))

    def cancel(self):
        if self._future is not None:
            self._future.cancel()
            self._future = None

    def _deliver(self, future, handlers):
        if future is not self._future or future.cancelled():
            return
        self._future = None
        callback, on_error = handlers
        try:
            result = future.result()
        except Exception as e:                      # noqa: BLE001 - l'errore va mostrato
            if on_error is not None:
                on_error(e)
                return
            self.owner.setToolTip(tr('Impossibile caricare i dati: ') + str(e))
            target = self._overlay if self._overlay is not None else self.owner
            if target.layout() is not None:
                label = QLabel(tr('Impossibile caricare i dati. Riprova cambiando pagina.'))
                label.setWordWrap(True)
                target.layout().addWidget(label)
            return
        if self._overlay is not None:
            self._overlay.hide()
        callback(result)
