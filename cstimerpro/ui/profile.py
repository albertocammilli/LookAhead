"""Profilo: riepilogo del periodo (giorno/settimana/mese/anno), record personali
con storico, andamento nel tempo, confronto tra periodi e attività.

La finestra sta qui; le pagine in `profile_pages`, i loro mattoni in `profile_widgets`."""

from __future__ import annotations

from cstimerpro.i18n import tr

from datetime import date, datetime

from PyQt6.QtCore import QSize, Qt, QTimer
from PyQt6.QtWidgets import (QComboBox, QDialog, QFrame, QGridLayout, QHBoxLayout, QLabel, QPushButton,
                             QSizePolicy, QStackedWidget, QVBoxLayout, QWidget)

from .. import analysis as A
from ..events import EVENT_ORDER, get_event
from ..timefmt import format_value
from . import motion
from .charts import ChartTheme, fmt_count, fmt_date
from .icons import event_icon, ui_icon
from .loading import LatestJob, Skeleton, profile_data, snapshot
from .personal import PersonalDialog
from .profile_pages import ActivityPage, ComparePage, RecordsPage, SummaryPage, TrendPage
from .profile_widgets import ResponsiveRow, heading, span_text, title_label
from .stage import Segmented
from .widgets import circle_pixmap, panel, separate_window_flags, show_full_screen

PAGES = [("summary", tr('Riepilogo'), "dashboard"), ("records", tr('Record'), "trophy"),
         ("trend", tr('Andamento'), "chart"), ("compare", tr('Confronto'), "sort"), ("activity", tr('Attività'), "calendar")]


class ProfileWindow(QDialog):
    def __init__(self, main, page: str = "records", embedded: bool = False, event: str | None = None):
        # finestra separata senza genitore: pulsante suo nella barra delle applicazioni
        super().__init__(main if embedded else None)
        self.main = main
        self.embedded = embedded
        if embedded:
            self.setWindowFlags(Qt.WindowType.Widget)
            self.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Ignored)
        else:
            self.setWindowFlags(separate_window_flags())
            self.setWindowIcon(main.windowIcon())
        s = main.settings
        self.millis, self.sep = s["millis"], s["decimal_sep"]
        self.theme = ChartTheme(s["colors"])
        self.muted = s.color("text_muted")
        self.setWindowTitle(tr('Profilo'))
        if not embedded:
            self.resize(1360, 900)
        self._requested_page = page
        self._requested_event = event              # evento da mostrare (None: quello della sessione)
        self.pending_day: int | None = None        # riepilogo di un giorno, appena ci sono i dati
        self.data = self.pbs = None                # dati del profilo (dal thread di analisi)
        self.views = []                            # copie delle sessioni (anche a fasi e di allenamento)
        self.pages = {}
        # disposizione dell'intestazione e della navigazione (None finché non ci sono i dati)
        self._nav_grid = None
        self._header_wide = None
        self._nav_wide = None                            # pagine già costruite (quando i dati sono pronti)
        self._shell = QVBoxLayout(self)
        self._shell.setContentsMargins(0, 0, 0, 0)
        self._skeleton = Skeleton()
        self._shell.addWidget(self._skeleton)
        self._cache_key = (main.data_revision, self.millis,
                           tuple((id(v), v.name, len(v.solves)) for v in main.store.sessions))
        self._job = LatestJob(self)
        self._closed = False
        self.finished.connect(self._on_finished)
        # la finestra compare subito con lo scheletro; i dati arrivano dopo
        QTimer.singleShot(0, self._start_loading)

    def _on_finished(self, _result):
        self._closed = True
        self._job.cancel()

    def _start_loading(self):
        if self._closed:                           # chiusa prima di cominciare: niente calcoli
            return
        cached = self.main.profile_cache
        if cached and cached[0] == self._cache_key:
            self._loaded(cached[1])
            return
        views = snapshot(self.main.store.sessions, self.millis)
        self._job.run(lambda: profile_data(views, self.millis) + (views,), self._loaded, self._load_failed)

    def _load_failed(self, error: Exception):
        label = QLabel(tr('Impossibile caricare i dati: ') + str(error))
        label.setWordWrap(True)
        self._shell.addWidget(label)
        self._skeleton.hide()

    def _loaded(self, result):
        self.main.profile_cache = (self._cache_key, result)
        self.data, self.pbs, self.views = result
        self._skeleton.hide()
        self._skeleton.deleteLater()
        self._populate()

    def _populate(self):
        main = self.main
        s = main.settings
        page = self._requested_page
        self.events = [e for e in EVENT_ORDER if e in self.data]
        cur = self._requested_event or main.store.current.event
        self.event = cur if cur in self.events else (self.events[0] if self.events else cur)

        content = QWidget()
        self._shell.addWidget(content)
        motion.enter(content, dy=0, ms=motion.SLOW)       # i dati arrivati sostituiscono lo scheletro
        root = QVBoxLayout(content)
        root.setContentsMargins(12, 10, 12, 10)
        root.setSpacing(9)
        root.addWidget(self._header())
        nav_host = QWidget()
        self._nav_grid = QGridLayout(nav_host)
        self._nav_grid.setContentsMargins(0, 0, 0, 0)
        self._nav_grid.setSpacing(6)
        self.nav = Segmented(PAGES)
        self.nav.set_icon_colors(self.muted, s.color("text"))
        for b in self.nav.buttons.values():
            b.setMinimumWidth(0)
        self.nav.changed.connect(self.show_page)
        self._event_host = QWidget()
        event_row = QHBoxLayout(self._event_host)
        event_row.setContentsMargins(0, 0, 0, 0)
        self.event_label = QLabel(tr('Evento'))
        self.event_label.setProperty("hint", True)
        event_row.addWidget(self.event_label)
        self.event_combo = QComboBox()
        self.event_combo.setIconSize(QSize(20, 20))
        cols = main.settings.icon_colors()
        for e in self.events:
            self.event_combo.addItem(event_icon(e, cols), get_event(e).name, e)
        self.event_combo.setCurrentIndex(max(0, self.event_combo.findData(self.event)))
        self.event_combo.setMinimumWidth(160)
        self.event_combo.currentIndexChanged.connect(self._event_changed)
        event_row.addWidget(self.event_combo)
        event_row.addStretch(1)
        root.addWidget(nav_host)
        self.stack = QStackedWidget()
        self._page_skeleton = Skeleton()
        self.stack.addWidget(self._page_skeleton)
        self._navigation_id = 0
        root.addWidget(self.stack, 1)
        self._factories = dict(summary=SummaryPage, records=RecordsPage, trend=TrendPage,
                               compare=ComparePage, activity=ActivityPage)
        # niente resize qui: la finestra è già ingrandita o a schermo intero (lo annullerebbe)
        if self.pending_day is not None:
            self.show_day(self.pending_day)
        else:
            self.show_page(page)
        self._layout_shell()

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if self._nav_grid is not None:
            self._layout_shell()

    def _layout_shell(self):
        """Intestazione e navigazione tornano su una riga nello spazio ampio."""
        wide = self.width() >= 1220
        if self._header_wide != wide:
            self._header_wide = wide
            parts = [self._header_intro, self._header_actions]
            if self._header_facts is not None:
                parts.append(self._header_facts)
            for part in parts:
                self._header_grid.removeWidget(part)
            if wide:
                self._header_grid.addWidget(self._header_intro, 0, 0)
                if self._header_facts is not None:
                    self._header_grid.addWidget(self._header_facts, 0, 1)
                self._header_grid.addWidget(self._header_actions, 0, 2)
                for col, stretch in enumerate((3, 5, 3)):
                    self._header_grid.setColumnStretch(col, stretch)
            else:
                self._header_grid.addWidget(self._header_intro, 0, 0)
                self._header_grid.addWidget(self._header_actions, 0, 1)
                if self._header_facts is not None:
                    self._header_grid.addWidget(self._header_facts, 1, 0, 1, 2)
                self._header_grid.setColumnStretch(0, 1)
                self._header_grid.setColumnStretch(1, 0)
                self._header_grid.setColumnStretch(2, 0)
        nav_wide = self.width() >= 1100
        if self._nav_wide != nav_wide:
            self._nav_wide = nav_wide
            self._nav_grid.removeWidget(self.nav)
            self._nav_grid.removeWidget(self._event_host)
            self._nav_grid.addWidget(self.nav, 0, 0)
            if nav_wide:
                self._nav_grid.addWidget(self._event_host, 0, 1)
            else:
                self._nav_grid.addWidget(self._event_host, 1, 0)
            self._nav_grid.setColumnStretch(0, 1)
            self._nav_grid.setColumnStretch(1, 0)

    # -- intestazione ---------------------------------------------------------------
    def _header(self) -> QFrame:
        p = panel()
        self._header_grid = QGridLayout(p)
        self._header_grid.setContentsMargins(12, 8, 12, 8)
        self._header_grid.setSpacing(8)
        self._header_intro = QWidget()
        intro = QHBoxLayout(self._header_intro)
        intro.setContentsMargins(0, 0, 0, 0)
        intro.setSpacing(10)
        avatar = QLabel()
        avatar.setFixedSize(44, 44)
        c = self.theme
        avatar.setStyleSheet(f"background: qlineargradient(x1:0, y1:0, x2:1, y2:1, stop:0 {c.accent.name()}, "
                             f"stop:1 {c.accent2.name()}); border-radius: 22px;")
        avatar.setPixmap(ui_icon("user", "#ffffff").pixmap(28, 28))
        avatar.setAlignment(Qt.AlignmentFlag.AlignCenter)
        intro.addWidget(avatar)
        col = QVBoxLayout()
        col.setSpacing(0)
        self.profile_name = title_label(self.main.personal.data["name"] or tr('Il tuo profilo'), 5)
        self.profile_name.setTextFormat(Qt.TextFormat.PlainText)
        col.addWidget(self.profile_name)
        self.profile_bio = QLabel(self.main.personal.data["bio"])
        self.profile_bio.setTextFormat(Qt.TextFormat.PlainText)
        self.profile_bio.setWordWrap(True)
        col.addWidget(self.profile_bio)
        self.profile_avatar = avatar
        self._update_personal_header()
        all_ed = self.data["all"]
        active_days = set(all_ed.days.tolist())
        st = A.streaks(active_days, date.today().toordinal())
        if all_ed.n:
            first = fmt_date(float(all_ed.dates.min()))
            # la serie più lunga sta sotto la serie attuale, nei dati qui accanto
            sub = QLabel(tr('Cubi dal {0}  ·  {1} eventi', f'{first}', f'{len(self.events)}'))
        else:
            sub = QLabel(tr('Ancora nessuna solve registrata'))
        sub.setProperty("hint", True)
        sub.setWordWrap(True)
        col.addWidget(sub)
        intro.addLayout(col, 1)
        self._header_facts = None
        if all_ed.n:
            days = tr('{0} giorni', f"{st['current']}") if st["current"] != 1 else tr('1 giorno')
            facts = [(tr('SOLVE'), fmt_count(all_ed.n), ""),
                     (tr('TEMPO DI CUBO'), span_text(float(all_ed.raws.sum())), ""),
                     (tr('GIORNI ATTIVI'), fmt_count(len(active_days)), ""),
                     (tr('SERIE ATTUALE'), days, tr('record {0}', f"{st['longest']}"))]
            fact_cards = []
            for cap, val, note in facts:
                box = QWidget()
                box_lay = QVBoxLayout(box)
                box_lay.setContentsMargins(0, 0, 0, 0)
                box_lay.setSpacing(0)
                box_lay.addWidget(heading(cap))
                row = QHBoxLayout()
                row.setSpacing(6)
                row.addWidget(title_label(val, 3))
                if note:
                    extra = QLabel(note)
                    extra.setProperty("hint", True)
                    row.addWidget(extra, 0, Qt.AlignmentFlag.AlignBottom)
                row.addStretch(1)
                box_lay.addLayout(row)
                fact_cards.append(box)
            self._header_facts = ResponsiveRow(4, 125)
            for fact in fact_cards:
                self._header_facts.addWidget(fact)
        self._header_actions = QWidget()
        actions = QHBoxLayout(self._header_actions)
        actions.setContentsMargins(0, 0, 0, 0)
        actions.setSpacing(8)
        actions.addStretch(1)
        personal = QPushButton(tr('Modifica profilo · Obiettivi'))
        personal.clicked.connect(self._edit_personal)
        actions.addWidget(personal)
        close = QPushButton(tr('Torna al timer') if self.embedded else tr('Chiudi'))
        close.clicked.connect(self.accept)
        close.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        actions.addWidget(close)
        return p

    def _update_personal_header(self):
        data = self.main.personal.data
        self.profile_name.setText(data["name"] or tr('Il tuo profilo'))
        self.profile_bio.setText(data["bio"])
        self.profile_bio.setVisible(bool(data["bio"]))
        pixmap = circle_pixmap(data["avatar"], 44, self.devicePixelRatioF())
        if pixmap is not None:
            self.profile_avatar.setPixmap(pixmap)
        else:
            self.profile_avatar.setPixmap(ui_icon("user", "#ffffff").pixmap(28, 28))

    def _edit_personal(self):
        # figlia del profilo: resta sopra alla finestra del profilo
        PersonalDialog(self.main, parent=self).exec()
        self._update_personal_header()

    def keyPressEvent(self, e):
        if e.key() == Qt.Key.Key_F11:
            if self.embedded:
                self.main.set_view_fullscreen(not self.main.isFullScreen())
            elif self.isFullScreen():
                self.showMaximized()
            else:
                show_full_screen(self)
            return
        super().keyPressEvent(e)

    def _ensure_page(self, key):
        if key not in self.pages:
            self.pages[key] = self._factories[key](self)
            self.stack.addWidget(self.pages[key])
        return self.pages[key]

    # -- navigazione ------------------------------------------------------------------
    def show_page(self, key: str):
        if self.data is None:                      # dati ancora in caricamento: la si apre dopo
            self._requested_page = key
            return
        self._navigation_id += 1
        request = self._navigation_id
        self.nav.set_value(key)
        self.stack.setCurrentWidget(self._page_skeleton)

        def open_page():
            if self._closed or request != self._navigation_id:
                return
            page = self._ensure_page(key)
            self.stack.setCurrentWidget(page)
            page.refresh()
            motion.switch_page(page, dy=14)
        QTimer.singleShot(16, open_page)

    def set_event(self, event: str):
        """Evento scelto dalla finestra principale (anche con il Profilo già aperto)."""
        self._requested_event = event
        if self.data is not None:
            i = self.event_combo.findData(event)
            if i >= 0 and i != self.event_combo.currentIndex():
                self.event_combo.setCurrentIndex(i)

    def _event_changed(self, i: int):
        self.event = self.event_combo.itemData(i)
        # durante il cambio di pagina (16 ms) c'è lo scheletro, che non ha refresh:
        # la pagina che sta arrivando legge già il nuovo evento
        page = self.stack.currentWidget()
        if page is not self._page_skeleton and hasattr(page, "refresh"):
            page.refresh()

    def show_day(self, ordinal: int):
        self._ensure_page("summary").set_period("day", datetime.combine(date.fromordinal(ordinal), datetime.min.time()))
        self.show_page("summary")

    # -- formattazione ----------------------------------------------------------------
    def sync_fullscreen(self):
        """Schermo intero della finestra principale cambiato (vista incorporata): niente da fare."""

    def fmt(self, v: float) -> str:
        return format_value(v, self.millis, self.sep)

    def ed(self, event: str | None = None) -> A.EventData | None:
        return self.data.get(event or self.event)

    def session_name(self, ed: A.EventData, idx: int) -> str:
        return ed.sessions[idx].name if 0 <= idx < len(ed.sessions) else "-"
