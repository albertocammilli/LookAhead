"""Caricamento delle analisi su copie dei dati, senza bloccare Qt."""
from concurrent.futures import ThreadPoolExecutor
from copy import copy
import numpy as np
from PyQt6.QtCore import Qt, QTimer
from PyQt6.QtWidgets import QWidget, QVBoxLayout, QHBoxLayout, QFrame, QLabel, QScrollArea
from PyQt6.QtGui import QPalette, QColor
from .. import analysis as A

POOL = ThreadPoolExecutor(max_workers=2, thread_name_prefix='analisi')


def snapshot(sessions):
    result = []
    for session in sessions:
        s = copy(session)
        s.solves = [copy(v) for v in session.solves]
        s.stats = copy(session.stats)
        s.stats.rolling = dict(session.stats.rolling)
        s.stats._extra = dict(session.stats._extra)
        result.append(s)
    return result


_CHART_DTYPE = np.dtype([('raw', np.int64), ('penalty', np.int32), ('date', np.float64)])


def chart_snapshot(session):
    """Copia immutabile dei soli campi usati dal grafico grande."""
    s = copy(session)
    s.solves = np.fromiter(((v.raw, v.penalty, v.date) for v in session.solves),
                           dtype=_CHART_DTYPE, count=len(session.solves))
    s.stats = copy(session.stats)
    s.stats.rolling = dict(session.stats.rolling)
    s.stats._extra = dict(session.stats._extra)
    return s


def profile_data(sessions, millis):
    data = A.collect(sessions, millis)
    return data, {ev: A.pb_history(ed) for ev, ed in data.items() if ev != 'all'}


class Skeleton(QWidget):
    def __init__(self, parent=None):
        super().__init__(parent)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(18, 18, 18, 18)
        lay.setSpacing(16)
        self.setAccessibleName('Caricamento dei dati')
        for height in (70, 40, 120, 260):
            row = QHBoxLayout()
            for i in range(3 if height == 120 else 1):
                block = QFrame()
                block.setProperty('panel', True)
                block.setMinimumHeight(height)
                row.addWidget(block)
            lay.addLayout(row, 1 if height == 260 else 0)


def run_latest(widget, fn, callback):
    """Consegna solo l'ultimo risultato richiesto; il timer muore col widget."""
    if not hasattr(widget, '_analysis_poll'):
        widget._analysis_poll = QTimer(widget, interval=25)
        areas = widget.findChildren(QScrollArea)
        if areas:
            viewport = areas[0].viewport()
            widget._analysis_overlay = Skeleton(viewport)
            widget._analysis_overlay.setAutoFillBackground(True)
            pal = widget._analysis_overlay.palette()
            if hasattr(widget, 'win'):
                pal.setColor(QPalette.ColorRole.Window, QColor(widget.win.main.settings.color('bg')))
            widget._analysis_overlay.setPalette(pal)
        def poll():
            future, ready = widget._analysis_job
            if not future.done():
                return
            widget._analysis_poll.stop()
            try:
                result = future.result()
            except Exception as e:
                widget.setToolTip('Impossibile caricare i dati: ' + str(e))
                target = getattr(widget, '_analysis_overlay', widget)
                if target.layout() is not None:
                    label = QLabel('Impossibile caricare i dati. Riprova cambiando pagina.')
                    label.setWordWrap(True)
                    target.layout().addWidget(label)
                return
            if hasattr(widget, '_analysis_overlay'):
                widget._analysis_overlay.hide()
            ready(result)
        widget._analysis_poll.timeout.connect(poll)
    if hasattr(widget, '_analysis_job'):
        widget._analysis_job[0].cancel()
    widget._analysis_job = (POOL.submit(fn), callback)
    if hasattr(widget, '_analysis_overlay'):
        overlay = widget._analysis_overlay
        overlay.setGeometry(overlay.parentWidget().rect())
        overlay.show()
        overlay.raise_()
    widget._analysis_poll.start()
