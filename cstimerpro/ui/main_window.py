"""Finestra principale."""

from __future__ import annotations

import math
import os
import sys
from concurrent.futures import ThreadPoolExecutor

from PyQt6.QtCore import QByteArray, QEvent, QProcess, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QGuiApplication
from PyQt6.QtWidgets import (QAbstractSpinBox, QApplication, QComboBox, QDialog, QDialogButtonBox,
                             QFormLayout, QHBoxLayout, QInputDialog, QLabel, QLineEdit, QMainWindow, QMenu,
                             QMessageBox, QPlainTextEdit, QPushButton, QScrollArea, QSplitter, QStackedWidget,
                             QTextEdit, QToolButton, QVBoxLayout, QWidget)

from .. import APP_NAME
from ..events import EVENT_ORDER, EVENTS, get_event
from ..model import Solve, default_name_number, session_name
from ..paths import cache_dir, scramble_file
from ..progress import record_hits
from ..stats import kind_size, trim_count
from ..timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_ms, format_solve, format_value, parse_manual, truncate
from .audio_input import STACKMAT_STATUS_COLORS, StackmatInput
from .background import BACKGROUND_KEYS, Central
from .charts import ChartTheme
from .icons import app_icon, event_icon, event_pixmap, ui_icon
from .notices import RecordBanner, Toast
from .personal import Dashboard, PersonalData
from .puzzle_view import PuzzleView
from .scramble_manager import ScrambleManager
from .session_chart import build_series
from .session_panel import SessionPanel, stat_kinds
from .solve_detail import SolveDetail
from .sounds import AlertSounds
from .stage import Segmented, TimerStage
from .theme import accent_text_color, build_stylesheet, is_dark, rgba
from .timer_controller import (HOLD, IDLE, INSPECT, INSPECT_HOLD, INSPECT_PENDING, INSPECT_READY, READY,
                               RUNNING, STOPPED, TIMING_STATES, TimerController)
from .widgets import ScrambleText, TimerDisplay, show_full_screen, show_maximized

# "Timer": barra spaziatrice, oppure uno Stackmat quando viene rilevato sul microfono
METHODS = [("space", "Timer", "keyboard"), ("manual", "Manuale", "manual")]
GLOW_KEYS = {"timer_hold", "timer_ready", "timer_inspect", "timer_inspect_late"}
NO_CUBE_STATES = {RUNNING, INSPECT, INSPECT_HOLD, INSPECT_READY}
# rotazione del cubo in pausa mentre si tiene premuta la barra: nulla deve mettersi
# in mezzo tra il rilascio e la partenza del timer
NO_SPIN_STATES = {HOLD, READY, INSPECT_PENDING}
# stati in cui la tastiera appartiene al timer (anche la ripetizione automatica dei tasti)
KEY_STATES = TIMING_STATES | {STOPPED, HOLD, READY, INSPECT_PENDING}
INSPECTION_STATES = {INSPECT, INSPECT_HOLD, INSPECT_READY}

# impostazioni che entrano nel foglio di stile o nel font dell'app (QSS rigenerato da capo)
STYLE_KEYS = {"theme", "colors", "panel_opacity", "corner_radius", "ui_font_family", "ui_font_size"}
STACKMAT_KEYS = {"input_method", "stackmat_auto", "stackmat_device", "stackmat_protocol", "stackmat_use_header",
                 "stackmat_channel"}
# impostazioni che non toccano lista, statistiche, grafico piccolo e riquadri personali
QUIET_KEYS = {
    "input_method", "hold_time", "stop_key", "timer_update", "inspection", "inspection_alert",
    "hide_while_timing", "confirm_delete", "int_unit", *STACKMAT_KEYS,
    "timer_glow", "timer_font_family", "timer_font_weight", "timer_seven_segment", "timer_size",
    "scramble_font_max", "scramble_font_min", "scramble_bold", "scramble_align", "scramble_click",
    "preview_show", "preview_mode", "preview_size", "preview_spin", "preview_spin_speed",
    "preview_arrows", "preview_arrow_ms", "preview_arrow_pause", "preview_reset_after_solve", "bg_gradient", "bg_glow", "bg_image", "bg_image_opacity", "bg_image_mode", "puzzle_colors",
    "chart_metrics", "chart_trend", "ui_scale", "notify_records", "notify_session_only", "notify_goals",
    "notify_kinds", "notify_ever", "notify_day", "notify_week", "notify_month", "notification_seconds",
    "large_view_mode",
}


class MainWindow(QMainWindow):
    save_error = pyqtSignal(str)

    def __init__(self, settings, store):
        super().__init__()
        self.settings = settings
        self.store = store
        self.personal = PersonalData()
        self.data_revision = 0
        self.profile_cache = None                   # (chiave, dati) dell'ultima apertura del Profilo
        self.setWindowTitle(APP_NAME)
        self.setWindowIcon(app_icon())
        self.setMinimumSize(1000, 640)

        self.scrambles = ScrambleManager(cache_dir(), scramble_file(), self)
        self.timer = TimerController(self)
        self.stackmat = StackmatInput(self)
        self.sounds = AlertSounds(self)
        self.detail_index: int | None = None       # solve mostrata nel dettaglio
        self.solve_scramble = ""                    # scramble della solve in corso
        self._scramble_wait_text = ""               # tabelle in preparazione nel generatore
        self._settings_dialog = None
        self.stackmat_status = ("off", "Stackmat non attivo")      # (codice, testo)
        self._stackmat_live = False             # arriva il segnale di uno Stackmat
        self._celebration_kinds: list[str] = []
        self._idle_raw = "-"
        self._embedded_view = None
        self._embedded_host = None
        self._view_normal_geometry = None
        self._view_initial_state = None
        # scala dell'interfaccia in uso: main.py la applica prima di creare la QApplication
        self.applied_scale = int(settings["ui_scale"])
        self._restart = False

        self._build()
        self._connect()
        # le viste si riempiono una volta sola, con _load_session (che calcola le statistiche)
        self.apply_settings(None, refresh=False)
        self._load_session(select_last=True)
        self.scrambles.warm_all()
        self._restore_geometry()

        self._save_store_timer = QTimer(self, singleShot=True, interval=400, timeout=self._save_store)
        self._save_pool = ThreadPoolExecutor(max_workers=1, thread_name_prefix="CsTimerSave")
        self._save_future = None
        self.save_error.connect(lambda msg: self.show_toast(f"Errore di salvataggio: {msg}", 5000))
        self._save_settings_timer = QTimer(self, singleShot=True, interval=500, timeout=self._save_settings)
        self._pending_keys: set = set()
        self._apply_timer = QTimer(self, singleShot=True, interval=35, timeout=self._apply_pending)
        self.settings.add_listener(self._on_settings_changed)
        QApplication.instance().installEventFilter(self)
        self.central.setFocus()

    # ============================================================================== costruzione
    def _build(self):
        self.central = Central()
        self.view_stack = QStackedWidget()
        self.view_stack.addWidget(self.central)
        self.setCentralWidget(self.view_stack)
        root = QHBoxLayout(self.central)
        root.setContentsMargins(18, 18, 18, 18)
        root.setSpacing(0)
        self.splitter = QSplitter(Qt.Orientation.Horizontal)
        self.splitter.setHandleWidth(18)
        self.splitter.setChildrenCollapsible(False)
        root.addWidget(self.splitter)

        # --- colonna sinistra: controlli, statistiche, tempi
        self.left = SessionPanel()
        self.left.setMinimumWidth(260)
        self.btn_summary = QToolButton()
        self.btn_summary.setToolTip("Riepilogo di oggi, della settimana, del mese (Ctrl+D)")
        self.btn_profile = QToolButton()
        self.btn_profile.setToolTip("Profilo: record, andamento, confronti tra periodi, attività (Ctrl+P)")
        self.btn_settings = QToolButton()
        self.btn_settings.setToolTip("Impostazioni (Ctrl+,)")
        for b in (self.btn_summary, self.btn_profile, self.btn_settings):
            b.setProperty("ghost", True)
            b.setIconSize(QSize(18, 18))
            b.setFixedSize(34, 34)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
            self.left.header.addWidget(b)
        self.event_combo = QComboBox()
        self.event_combo.setIconSize(QSize(22, 22))
        self.event_combo.setToolTip("Evento")
        for eid in EVENT_ORDER:
            self.event_combo.addItem(EVENTS[eid].name, eid)
        cap = QLabel("EVENTO")
        cap.setProperty("heading", True)
        self.left.controls.insertWidget(0, cap)
        self.left.controls.insertWidget(1, self.event_combo)
        mrow = QHBoxLayout()
        mrow.setSpacing(8)
        self.method_seg = Segmented(METHODS)
        for i, (mid, label, _) in enumerate(METHODS):
            self.method_seg.buttons[mid].setToolTip(
                {"space": "Barra spaziatrice, o uno Stackmat collegato al microfono (rilevato da solo)",
                 "manual": "Inserimento manuale"}[mid] + f"  (Alt+{i + 1})")
        mrow.addWidget(self.method_seg, 1)
        self.sm_dot = QLabel()
        self.sm_dot.setFixedSize(10, 10)
        self.sm_dot.setToolTip("Stato Stackmat")
        mrow.addWidget(self.sm_dot)
        self.left.controls.addLayout(mrow)
        self.left_scroll = QScrollArea()
        self.left_scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        self.left_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.left_scroll.setWidgetResizable(True)
        self.left_scroll.setMinimumWidth(260)
        self.left.setMinimumHeight(760)
        self.left_scroll.setWidget(self.left)
        self.splitter.addWidget(self.left_scroll)

        # --- colonna centrale: scramble, cubo + tempo, medie
        center = QWidget()
        cl = QVBoxLayout(center)
        cl.setContentsMargins(0, 4, 0, 4)
        cl.setSpacing(6)
        self.scramble_bar = QWidget()
        sb = QHBoxLayout(self.scramble_bar)
        sb.setContentsMargins(0, 0, 0, 0)
        sb.setSpacing(4)
        self.btn_last = QToolButton()
        self.btn_last.setToolTip("Scramble precedente (Ctrl+←)")
        self.btn_reroll = QToolButton()
        self.btn_reroll.setToolTip("Nuovo scramble (Ctrl+→)")
        for b in (self.btn_last, self.btn_reroll):
            b.setProperty("ghost", True)
            b.setIconSize(QSize(18, 18))
            b.setFixedSize(36, 36)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
        spacer = QWidget()
        spacer.setFixedWidth(76)
        sb.addWidget(spacer)
        self.scramble_text = ScrambleText()
        self.scramble_text.setToolTip("Tasto destro: copia lo scramble")
        self.scramble_text.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        sb.addWidget(self.scramble_text, 1)
        sb.addWidget(self.btn_last, 0, Qt.AlignmentFlag.AlignVCenter)
        sb.addWidget(self.btn_reroll, 0, Qt.AlignmentFlag.AlignVCenter)
        cl.addWidget(self.scramble_bar)

        # cubo + tempo
        self.timer_display = TimerDisplay()          # con l'alone disegnato da sé (set_glow)
        self.preview = PuzzleView()
        self.preview_toggle = Segmented([("2d", "2D", None), ("3d", "3D", None)], compact=True)
        self.preview_toggle.buttons["2d"].setToolTip("Net 2D con tutte le facce")
        self.preview_toggle.buttons["3d"].setToolTip("Vista 3D: trascina per ruotare, doppio clic per reimpostare")
        for b in self.preview_toggle.buttons.values():
            b.setFixedSize(38, 24)
        manual = QWidget()
        mp = QVBoxLayout(manual)
        mp.setContentsMargins(0, 0, 0, 0)
        mp.setSpacing(8)
        mrow2 = QHBoxLayout()
        mrow2.setSpacing(18)
        self.manual_input = QLineEdit()
        self.manual_input.setProperty("bigInput", True)
        self.manual_input.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.manual_input.setPlaceholderText("tempo")
        mrow2.addWidget(self.manual_input, 1)
        raw_col = QVBoxLayout()
        raw_col.setSpacing(0)
        cap = QLabel("")
        cap.setProperty("hint", True)
        self.manual_raw = QLabel("-")
        raw_col.addStretch(1)
        raw_col.addWidget(cap)
        raw_col.addWidget(self.manual_raw)
        raw_col.addStretch(1)
        mrow2.addLayout(raw_col)
        mp.addLayout(mrow2)
        self.manual_hint = QLabel("Invio per registrare  ·  1234 = 12.34  ·  '+' finale = +2 già compreso "
                                  "(16.48+ = 14.48 sul timer)  ·  'dnf' = DNF")
        self.manual_hint.setProperty("hint", True)
        self.manual_hint.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.manual_hint.setWordWrap(True)
        self.manual_input.setToolTip(self.manual_hint.text())
        self.manual_hint.hide()
        self._manual_h = 0
        self.stage = TimerStage(self.timer_display, self.preview, self.preview_toggle, manual, self._fit_manual)
        cl.addWidget(self.stage, 1)

        self.chips = QWidget()
        ch = QHBoxLayout(self.chips)
        ch.setContentsMargins(0, 0, 0, 0)
        ch.setSpacing(10)
        ch.addStretch(1)
        self.chip_ao5 = QLabel()
        self.chip_ao12 = QLabel()
        for c in (self.chip_ao5, self.chip_ao12):
            c.setProperty("statChip", True)
            c.setTextFormat(Qt.TextFormat.RichText)
            ch.addWidget(c)
        ch.addStretch(1)
        cl.addWidget(self.chips)
        self.status_line = QLabel()
        self.status_line.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.status_line.setProperty("hint", True)
        self.status_line.setWordWrap(True)
        cl.addWidget(self.status_line)
        for w in (self.chips, self.status_line, self.scramble_bar):
            sp = w.sizePolicy()
            sp.setRetainSizeWhenHidden(True)
            w.setSizePolicy(sp)
        self.splitter.addWidget(center)

        # --- colonna destra: dettaglio della solve
        self.detail = SolveDetail()
        inner = QWidget()
        il = QVBoxLayout(inner)
        il.setContentsMargins(0, 0, 4, 0)
        il.setSpacing(0)
        il.addWidget(self.detail.frame)
        il.addStretch(1)
        self.right = QScrollArea()
        self.right.setWidget(inner)
        self.right.setWidgetResizable(True)
        self.right.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.right.setFrameShape(QScrollArea.Shape.NoFrame)
        self.right.setMinimumWidth(290)
        detail_scroll = self.right
        self.right = QWidget()
        right_layout = QVBoxLayout(self.right)
        right_layout.setContentsMargins(0, 0, 0, 0)
        right_layout.setSpacing(0)
        right_layout.addWidget(detail_scroll, 1)
        self.dashboard = Dashboard(self)
        right_layout.addWidget(self.dashboard)
        self.splitter.addWidget(self.right)
        self.splitter.setStretchFactor(0, 0)
        self.splitter.setStretchFactor(1, 1)
        self.splitter.setStretchFactor(2, 0)

        # messaggi temporanei e riquadro dei record
        self.toast = Toast(self.central, self._place_toast)
        self.record_banner = RecordBanner(self.central, self._place_celebration)
        self.record_banner.clicked.connect(self._celebration_menu)

        for w in (self.btn_settings, self.btn_profile, self.btn_summary, self.event_combo, self.btn_last,
                  self.btn_reroll):
            w.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self._chart_session = None                  # sessione mostrata nel grafico piccolo

    def _connect(self):
        self.btn_settings.clicked.connect(lambda: self.open_settings())
        self.btn_profile.clicked.connect(lambda: self.open_profile("records"))
        self.btn_summary.clicked.connect(lambda: self.open_profile("summary"))
        self.event_combo.activated.connect(lambda i: self.change_event(self.event_combo.itemData(i)))
        self.method_seg.changed.connect(lambda m: self.settings.set("input_method", m))
        self.btn_last.clicked.connect(self.previous_scramble)
        self.btn_reroll.clicked.connect(self.reroll)
        self.preview_toggle.changed.connect(lambda m: self.settings.set("preview_mode", m))
        self.timer_display.layout_changed.connect(self.stage.relayout)
        self.scramble_text.clicked.connect(self._scramble_clicked)
        self.scramble_text.customContextMenuRequested.connect(self._scramble_menu)
        self.manual_input.returnPressed.connect(self._manual_submit)
        self.manual_input.textEdited.connect(lambda _: self._set_manual_invalid(False))

        self.left.session_selected.connect(self.switch_session)
        self.left.new_session.connect(self.new_session_dialog)
        self.left.manage_sessions.connect(self.open_session_manager)
        self.left.rename_session.connect(self.rename_session)
        cp = self.left.chart_panel
        cp.expand.connect(self.open_chart)
        cp.chart.solve_clicked.connect(lambda _key, i: self.show_detail(i))
        self.left.delete_session.connect(self.delete_session)
        self.left.solve_selected.connect(self.show_detail)
        self.left.stats_cell.connect(self.show_stat_details)
        self.left.penalty_request.connect(self.set_penalty)
        self.left.delete_request.connect(self.delete_solve)
        self.left.copy_request.connect(self._copy_solve)
        self.left.averages_changed.connect(lambda avgs: self.settings.set("stats_averages", avgs))
        self.left.average_clicked.connect(self.show_average_at)

        self.detail.btn_plus2.clicked.connect(lambda on: self._detail_penalty(PEN_PLUS2 if on else PEN_OK))
        self.detail.btn_dnf.clicked.connect(lambda on: self._detail_penalty(PEN_DNF if on else PEN_OK))
        self.detail.btn_delete.clicked.connect(lambda: self.delete_solve(self.detail_index))
        self.detail.comment_box.textChanged.connect(self._comment_changed)

        self.timer.display.connect(self._on_timer_display)
        self.timer.finished.connect(self._on_timer_finished)
        self.timer.started.connect(self._on_timer_started)
        self.timer.state_changed.connect(self._on_timer_state)
        self.timer.alert.connect(self._on_inspection_alert)

        self.scrambles.changed.connect(self._on_scramble_changed)
        self.scrambles.status.connect(self._on_scramble_status)
        self.scrambles.error.connect(lambda msg: self.show_toast("Errore nel generatore di scramble", 5000)
                                     or print(msg))
        self.stackmat.state.connect(self.timer.stackmat_state)
        self.stackmat.status.connect(self._on_stackmat_status)

    # ============================================================================== impostazioni
    def _on_settings_changed(self, keys):
        # le modifiche ravvicinate (es. trascinando uno slider) vengono applicate insieme
        self._pending_keys |= set(keys)
        self._apply_timer.start()
        self._save_settings_timer.start()

    def _apply_pending(self):
        keys, self._pending_keys = self._pending_keys, set()
        if keys:
            self.apply_settings(keys)

    def apply_settings(self, keys, refresh: bool = True):
        """Applica le impostazioni cambiate (`keys`; None = tutte). Si rifà solo il
        necessario: il foglio di stile, per esempio, ripassa ogni widget (~0,8 s con
        molte solve) e si rigenera soltanto se cambia una chiave che contiene."""
        all_keys = keys is None
        keys = set() if all_keys else set(keys)

        def changed(*names) -> bool:
            return all_keys or not keys.isdisjoint(names)

        if changed(*STYLE_KEYS):
            app = QApplication.instance()
            app.setFont(QFont(self.settings["ui_font_family"], int(self.settings["ui_font_size"])))
            app.setStyleSheet(build_stylesheet(self.settings.values))
        if changed(*BACKGROUND_KEYS):
            self.central.apply_settings(self.settings)
            if self._embedded_host is not None:
                self._embedded_host.apply_settings(self.settings)
        if changed("theme", "colors", "puzzle_colors"):
            self._apply_colors()
        self._apply_chart(changed)
        self._apply_timer_display(changed)
        self._apply_preview()
        self._apply_input(changed)
        self._apply_list()
        if not all_keys and "millis" in keys:
            self._load_session(select_last=False)
        elif refresh and (all_keys or not keys <= QUIET_KEYS):
            self._refresh_views()
        self._update_status_line()
        self.stage.relayout()

    def _apply_colors(self):
        """Icone e colori che dipendono dal tema o dai colori dei puzzle."""
        c = self.settings["colors"]
        muted = c["text_muted"]
        self.btn_settings.setIcon(ui_icon("gear", muted))
        self.btn_profile.setIcon(ui_icon("user", muted))
        self.btn_summary.setIcon(ui_icon("dashboard", muted))
        self.left.chart_panel.set_theme(ChartTheme(c), muted)
        self.btn_last.setIcon(ui_icon("back", muted))
        self.btn_reroll.setIcon(ui_icon("reroll", muted))
        self.method_seg.set_icon_colors(muted, accent_text_color(c))
        self.left.set_icons(muted)
        self.left.brand_icon.setPixmap(event_pixmap("333", 24, self.settings.icon_colors()))
        self.detail.set_icons(muted, rgba(c["text"], 0.08))
        self._refresh_event_icons()
        self.manual_raw.setStyleSheet(f"color: {muted};")
        self.preview.shadow = QColor(0, 0, 0, 110 if is_dark(c["bg"]) else 45)

    def _apply_chart(self, changed):
        s = self.settings
        chart = self.left.chart_panel.chart
        if changed("millis", "decimal_sep"):
            chart.fmt = lambda v: format_value(v, s["millis"], s["decimal_sep"])
        chart.set_trend(bool(s["chart_trend"]))
        self.left.chart_panel.setVisible(bool(s["chart_show"]))

    def _apply_timer_display(self, changed):
        s = self.settings
        c = s["colors"]
        colors = changed("theme", "colors")
        if colors or changed("timer_font_family", "timer_font_weight", "timer_seven_segment", "timer_size"):
            self.timer_display.configure(s["timer_font_family"], s["timer_font_weight"],
                                         s["timer_seven_segment"], s["timer_size"], c["text_muted"])
        if changed("timer_font_family"):
            self._manual_h = 0          # i font della casella manuale vanno ricalcolati
        if colors or changed("scramble_font_family", "scramble_font_max", "scramble_font_min",
                             "scramble_bold", "scramble_align"):
            self.scramble_text.configure(s["scramble_font_family"], s["scramble_font_max"],
                                         s["scramble_font_min"], s["scramble_bold"], s["scramble_align"],
                                         c["text"], c["text_muted"])
        if changed("scramble_font_family", "detail_font_size"):
            self.detail.set_fonts(s["scramble_font_family"], s["detail_font_size"])
        if not s["timer_glow"]:
            self.timer_display.set_glow(None)

    def _apply_preview(self):
        """Anteprima accanto al tempo."""
        s = self.settings
        self.preview.set_mode(s["preview_mode"])
        self.preview.configure_spin(s["preview_spin"], s["preview_spin_speed"])
        self.preview.configure_turns(s["preview_arrow_ms"], s["preview_arrow_pause"])
        self.preview_toggle.set_value(s["preview_mode"])
        self._apply_puzzle_colors()

    def _apply_input(self, changed):
        """Metodo di inserimento, timer e ascolto dello Stackmat."""
        s = self.settings
        method = s["input_method"]
        self.method_seg.set_value(method)
        self.stage.set_mode("manual" if method == "manual" else "display")
        self.stage.set_cube(enabled=bool(s["preview_show"]), scale=int(s["preview_size"]) / 100)
        self._configure_timer()
        listen = self._stackmat_listening()
        if changed(*STACKMAT_KEYS):
            if listen:
                self.stackmat.start(s["stackmat_device"], s["stackmat_protocol"],
                                    s["stackmat_use_header"], int(s["stackmat_channel"]))
            else:
                self.stackmat.stop()
                self._set_stackmat_live(False)
        self.sm_dot.setVisible(listen)
        if changed("input_method"):
            if method == "manual":
                self.manual_input.setFocus()
            elif QApplication.focusWidget() is self.manual_input:
                self.central.setFocus()

    def _apply_list(self):
        s = self.settings
        m = self.left.model
        m.millis, m.sep = s["millis"], s["decimal_sep"]
        m.newest_first = s["list_newest_first"]
        m.highlight_pb = s["highlight_pb"]
        m.pb_color = QColor(s.color("pb"))

    def _fit_manual(self, h: int):
        """Dimensiona casella e tempo grezzo in base allo spazio (chiamato dallo stage)."""
        if h == self._manual_h:
            return
        self._manual_h = h
        s = self.settings
        f = QFont(s["timer_font_family"])
        f.setPixelSize(max(24, int(h * 0.76)))
        f.setWeight(QFont.Weight.DemiBold)
        self.manual_input.setFont(f)
        self.manual_input.setStyleSheet(f"QLineEdit {{ font-size: {max(24, int(h * 0.76))}px; font-weight: 600; }}")
        self.manual_input.setFixedHeight(h)
        rf = QFont(s["timer_font_family"])
        rf.setPixelSize(max(18, int(h * 0.42)))
        self.manual_raw.setFont(rf)
        self.manual_raw.setMinimumWidth(int(h * 1.2))

    def _apply_puzzle_colors(self):
        kind = self.current_event().puzzle
        self.preview.set_puzzle(kind)
        self.preview.set_colors(self.settings.puzzle_face_colors(kind), self.settings.puzzle_color("puzzle_body"))

    def _refresh_event_icons(self):
        cols = self.settings.icon_colors()
        for i in range(self.event_combo.count()):
            self.event_combo.setItemIcon(i, event_icon(self.event_combo.itemData(i), cols))

    def _stackmat_listening(self) -> bool:
        return self.settings["input_method"] == "space" and bool(self.settings["stackmat_auto"])

    def effective_method(self) -> str:
        """Metodo del timer in questo momento: "Timer" diventa "stackmat" finché arriva il
        segnale di uno Stackmat, altrimenti resta la barra spaziatrice."""
        method = self.settings["input_method"]
        return "stackmat" if method == "space" and self._stackmat_live else method

    def _set_stackmat_live(self, live: bool):
        if live == self._stackmat_live:
            return
        self._stackmat_live = live
        # il cambio avviene solo a timer fermo: una solve in corso finisce con il metodo con cui è partita
        if self.timer.state == IDLE:
            self._configure_timer()
        self.show_toast("Stackmat collegato: i tempi arrivano dal timer" if live
                        else "Stackmat scollegato: di nuovo la barra spaziatrice")

    def _configure_timer(self):
        s = self.settings
        ev = self.current_event()
        self.timer.configure(self.effective_method(), s["hold_time"], s["stop_key"], s["timer_update"],
                             s["millis"], bool(s["inspection"]) and not ev.blind, s["decimal_sep"])

    def _save_settings(self):
        try:
            self.settings.save()
        except OSError:
            pass

    # ============================================================================== sessioni / eventi
    def current_event(self):
        return get_event(self.store.current.event)

    def _load_session(self, select_last=True):
        s = self.store.current
        s.ensure_stats(self.settings["millis"])         # ricalcolo solo se non sono aggiornate
        self.left.model.set_session(s)
        idx = self.event_combo.findData(s.event)
        if idx >= 0:
            self.event_combo.setCurrentIndex(idx)
        self._apply_puzzle_colors()
        self._configure_timer()
        self.scrambles.set_priority(s.event)
        self._on_scramble_changed(s.event)
        if select_last or self.detail_index is None or self.detail_index >= len(s.solves):
            self.detail_index = len(s.solves) - 1 if s.solves else None
        self._refresh_views()

    def _refresh_views(self, *, refresh_dashboard=True, refresh_model=True):
        if refresh_dashboard:
            self.dashboard.refresh()
        s = self.store.current
        s_colors = self.settings.icon_colors()
        # solo le sessioni dell'evento corrente: l'evento si sceglie con la tendina sopra
        same_event = [x for x in self.store.sessions if x.event == s.event]
        self.left.set_sessions(same_event, self.store.current_id, s_colors)
        if refresh_model:
            self.left.model.refresh()
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        self.left.stats.update_stats(s.stats, millis, sep, QColor(self.settings.color("pb")),
                                     stat_kinds(self.settings["stats_averages"]))
        if self.settings["show_summary"]:
            mean = s.stats.mean()
            self.left.summary.setText(f"{s.stats.count_ok()}/{s.stats.count()}  ·  "
                                      f"media {format_value(mean, millis, sep)}")
            self.left.summary.show()
        else:
            self.left.summary.hide()
        tc = self.settings.color("text")
        big = int(self.settings["ui_font_size"]) + 9
        for chip, n in ((self.chip_ao5, 5), (self.chip_ao12, 12)):
            chip.setText(f"ao{n}&nbsp;&nbsp;<span style='color:{tc}; font-weight:600; font-size:{big}pt'>"
                         f"{format_value(s.stats.avg_current(n), millis, sep)}</span>")
        self._refresh_chart()
        self._refresh_detail()
        self._refresh_idle_text()

    def _refresh_chart(self):
        if not self.settings["chart_show"]:
            return
        s = self.store.current
        series = build_series(s, ["single"], 0, self.settings["millis"], with_lines=False)
        # cambiando sessione lo zoom riparte da capo
        self.left.chart_panel.chart.set_series([series], keep_view=self._chart_session == s.id)
        self._chart_session = s.id

    def _refresh_detail(self):
        s = self.store.current
        i = self.detail_index
        if i is None or not (0 <= i < len(s.solves)):
            self.detail.show_solve(None, None, "", False, ".")
            self.left.select_solve(None)
        else:
            self.detail.show_solve(s.solves[i], i + 1, get_event(s.event).name,
                                   self.settings["millis"], self.settings["decimal_sep"],
                                   is_last=(i == len(s.solves) - 1))
            self.left.select_solve(i)

    def _refresh_idle_text(self):
        s = self.store.current
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        if s.solves:
            last = s.solves[-1]
            final = format_solve(last.raw, last.penalty, millis, sep)
            raw = format_ms(truncate(last.raw, millis), millis, sep)
        else:
            final = format_ms(0, millis, sep)
            raw = "-"
        self._idle_raw = raw
        self.timer.set_idle_text(final)
        self.manual_raw.setText(raw)
        if self.timer.state != RUNNING:
            self.timer_display.set_raw(raw if s.solves else "")

    def switch_session(self, sid: str):
        if self.timer.state in TIMING_STATES or sid == self.store.current_id:
            return
        if self.store.find(sid) is None:
            return
        self.store.current_id = sid
        self.store.touch()
        self._load_session(select_last=True)
        self._schedule_store_save()

    def change_event(self, event_id: str):
        """Cambio evento: una sessione non mescola mai puzzle diversi."""
        cur = self.store.current
        if event_id == cur.event:
            return
        target = self.store.session_for_event(event_id)
        if target is not None:
            self.store.current_id = target.id
        elif not cur.solves:
            # sessione vuota: diventa la sessione del nuovo evento (il nome predefinito segue il cubo)
            old_name = get_event(cur.event).name
            num = default_name_number(cur.name)
            if num is not None and cur.name == session_name(num, cur.event):
                cur.name = self.store.unique_name(session_name(num, event_id))
            elif cur.name == old_name or cur.name.startswith(old_name + " ("):
                cur.name = self.store.default_name(event_id)
            cur.event = event_id
        else:
            target = self.store.new_session(event_id)
            self.show_toast(f"Creata la sessione “{target.name}”")
        self.store.touch()
        self._load_session(select_last=True)
        self._schedule_store_save()

    def new_session_dialog(self):
        dlg = QDialog(self)
        dlg.setWindowTitle("Nuova sessione")
        form = QFormLayout(dlg)
        form.setContentsMargins(18, 18, 18, 18)
        form.setSpacing(10)
        combo = QComboBox()
        combo.setIconSize(QSize(20, 20))
        cols = self.settings.icon_colors()
        for eid in EVENT_ORDER:
            combo.addItem(event_icon(eid, cols), EVENTS[eid].name, eid)
        combo.setCurrentIndex(combo.findData(self.store.current.event))
        name = QLineEdit(self.store.default_name(self.store.current.event))
        combo.currentIndexChanged.connect(lambda i: name.setText(self.store.default_name(combo.itemData(i))))
        form.addRow("Evento", combo)
        form.addRow("Nome", name)
        bb = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        bb.button(QDialogButtonBox.StandardButton.Ok).setText("Crea")
        bb.button(QDialogButtonBox.StandardButton.Cancel).setText("Annulla")
        bb.accepted.connect(dlg.accept)
        bb.rejected.connect(dlg.reject)
        form.addRow(bb)
        name.selectAll()
        name.setFocus()
        if dlg.exec() == QDialog.DialogCode.Accepted:
            nm = name.text().strip() or None
            self.store.new_session(combo.currentData(), nm)
            self._load_session(select_last=True)
            self._schedule_store_save()
        self.central.setFocus()

    def rename_session(self):
        s = self.store.current
        text, ok = QInputDialog.getText(self, "Rinomina sessione", "Nuovo nome:", QLineEdit.EchoMode.Normal, s.name)
        if ok and text.strip():
            s.name = text.strip()
            self._refresh_views()
            self._schedule_store_save()
        self.central.setFocus()

    def delete_session(self):
        s = self.store.current
        n = len(s.solves)
        msg = (f"Eliminare la sessione “{s.name}” ({get_event(s.event).name})"
               + (f" con {n} tempi" if n else "") + "?\n\nL'operazione non si può annullare.")
        if self._confirm("Elimina sessione", msg, "Elimina"):
            self.store.delete_session(s.id)
            self._load_session(select_last=True)
            self._schedule_store_save()
            self.show_toast("Sessione eliminata")
        self.central.setFocus()

    # ============================================================================== solve
    def _on_timer_started(self):
        self.solve_scramble = self.scrambles.current.get(self.store.current.event) or ""

    def _on_timer_finished(self, raw_ms: int, penalty: int):
        self.add_solve(raw_ms, penalty, self.solve_scramble)

    def add_solve(self, raw_ms: int, penalty: int, scramble: str):
        first_today = not self.dashboard.has_solves_today()
        s = self.store.current
        solve = Solve(raw=int(raw_ms), penalty=penalty, scramble=scramble)
        model = self.left.model
        incremental = model.session is s
        if incremental:
            model.begin_append()
        s.add_solve(solve)
        if incremental:
            model.end_append()
        else:
            model.set_session(s)
        if self.settings["notify_records"]:
            self._notify_records(s)
        self.dashboard.solve_added(solve)
        self.dashboard.refresh(celebrate=first_today)
        if self.settings["preview_reset_after_solve"]:
            self.preview.reset_view(animate=True)   # verde davanti, bianco sopra
        self.detail_index = len(s.solves) - 1
        self.scrambles.next(s.event)
        self._refresh_views(refresh_dashboard=False, refresh_model=False)
        self._schedule_store_save(s.id)

    def _notify_records(self, session):
        s = self.settings
        periods = [k for k in ("ever", "day", "week", "month") if s["notify_" + k]]
        only_session = s["notify_session_only"]
        hits = record_hits([session] if only_session else self.store.sessions, session, list(s["notify_kinds"]),
                           periods, ever_label=" della sessione" if only_session else "")
        if hits:
            # i tipi citati: con un clic sul riquadro si possono togliere dalle notifiche
            self.celebrate("\n".join(m for _, m in hits), [k for k, _ in hits])

    def _manual_submit(self):
        text = self.manual_input.text()
        res = parse_manual(text, self.settings["int_unit"])
        if res is None:
            self._set_manual_invalid(True)
            t = text.strip()
            # "1.50+": il tempo sarebbe valido, ma non può comprendere i 2 secondi del +2
            short = t.endswith("+") and parse_manual(t[:-1], self.settings["int_unit"]) is not None
            self.show_toast("Con il +2 il tempo deve superare 2 secondi" if short else "Tempo non valido")
            return
        raw, pen = res
        scramble = self.scrambles.current.get(self.store.current.event) or ""
        self.manual_input.clear()
        self.add_solve(raw, pen, scramble)

    def _set_manual_invalid(self, on: bool):
        self.manual_input.setProperty("invalid", on)
        self.manual_input.style().unpolish(self.manual_input)
        self.manual_input.style().polish(self.manual_input)

    def show_detail(self, index: int):
        self.detail_index = index
        self._refresh_detail()

    def _detail_penalty(self, pen: int):
        if self.detail_index is not None:
            self.set_penalty(self.detail_index, pen)

    def set_penalty(self, index: int, pen: int):
        s = self.store.current
        if index is None or not (0 <= index < len(s.solves)):
            return
        s.set_penalty(index, pen)                   # si ricalcolano solo le medie che la contengono
        self.detail_index = index
        self._refresh_views()
        self._schedule_store_save(s.id)

    def delete_solve(self, index):
        s = self.store.current
        if index is None or not (0 <= index < len(s.solves)):
            return
        sv = s.solves[index]
        if self.settings["confirm_delete"]:
            t = format_solve(sv.raw, sv.penalty, self.settings["millis"], self.settings["decimal_sep"])
            if not self._confirm("Elimina solve", f"Eliminare la solve #{index + 1} ({t})?", "Elimina"):
                self.central.setFocus()
                return
        s.delete_solve(index)
        self.detail_index = len(s.solves) - 1 if s.solves else None
        self._refresh_views()
        self._schedule_store_save(s.id)
        self.show_toast("Solve eliminata")
        self.central.setFocus()

    def _comment_changed(self):
        if self.detail._loading or self.detail_index is None:
            return
        s = self.store.current
        if 0 <= self.detail_index < len(s.solves):
            s.solves[self.detail_index].comment = self.detail.comment_box.toPlainText()
            self.left.model.dataChanged.emit(self.left.model.index(0, 1),
                                             self.left.model.index(self.left.model.rowCount() - 1, 1))
            self._schedule_store_save(s.id)

    def _copy_solve(self, index: int, what: str):
        s = self.store.current
        if not (0 <= index < len(s.solves)):
            return
        sv = s.solves[index]
        if what == "time":
            txt = format_solve(sv.raw, sv.penalty, self.settings["millis"], self.settings["decimal_sep"])
        else:
            txt = sv.scramble
        QGuiApplication.clipboard().setText(txt)
        self.show_toast("Copiato negli appunti")

    def show_stat_details(self, row: str, col: str):
        """Tempi che compongono un valore della tabella (row: "single", "mo3", "ao50"...)."""
        s = self.store.current
        st = s.stats
        if not s.solves:
            return
        if row == "single":
            i = st.best("single")[1] if col == "best" else len(s.solves) - 1
            if i >= 0:
                self.show_detail(i)
            return
        if col == "best":
            end = st.best(row)[1]
        else:
            end = len(s.solves) - 1
        self.show_average_at(row, end, "migliore" if col == "best" else "attuale")

    def show_average_at(self, kind: str, end: int, word: str = ""):
        """Media `kind` ("mo3", "ao5"...) che termina nella solve `end`, con i tempi esclusi
        tra parentesi: dalla tabella delle statistiche o cliccando ao5 / ao12 nella lista."""
        s = self.store.current
        st = s.stats
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        n = kind_size(kind)
        val = float(st.series(kind)[end]) if 0 <= end < st.count() else math.nan
        if end < 0 or end + 1 < n or math.isnan(val):
            self.show_toast(f"Servono almeno {n} solve per {kind}")
            return
        start = end - n + 1
        vals = st.vals[start:end + 1]
        trimmed = set()
        if kind.startswith("ao"):
            k = trim_count(n)
            order = sorted(range(n), key=lambda j: (vals[j], j))
            trimmed = set(order[:k]) | set(order[n - k:])
        title = f"{kind} {word}".strip() if word else f"{kind} alla solve {end + 1}"
        lines = [f"{title}: {format_value(val, millis, sep)}",
                 f"solve {start + 1}-{end + 1}" + ("  (tra parentesi i tempi esclusi)" if trimmed
                                                   else "  (media semplice, nessun tempo escluso)"), ""]
        for j in range(n):
            sv = s.solves[start + j]
            t = format_solve(sv.raw, sv.penalty, millis, sep)
            if j in trimmed:
                t = f"({t})"
            lines.append(f"{start + j + 1}. {t}   {sv.scramble}")
        self.show_detail(end)
        self._text_dialog(f"Dettaglio {kind}", "\n".join(lines))

    def _text_dialog(self, title: str, text: str):
        dlg = QDialog(self)
        dlg.setWindowTitle(title)
        dlg.resize(620, 460)
        lay = QVBoxLayout(dlg)
        box = QPlainTextEdit(text)
        box.setReadOnly(True)
        f = box.font()
        f.setFamily(self.settings["scramble_font_family"])
        box.setFont(f)
        lay.addWidget(box)
        row = QHBoxLayout()
        row.addStretch(1)
        cp = QPushButton("Copia")
        cp.clicked.connect(lambda: (QGuiApplication.clipboard().setText(text), self.show_toast("Copiato")))
        close = QPushButton("Chiudi")
        close.clicked.connect(dlg.accept)
        row.addWidget(cp)
        row.addWidget(close)
        lay.addLayout(row)
        dlg.exec()
        self.central.setFocus()

    # ============================================================================== scramble
    def _on_scramble_changed(self, event_id: str):
        if event_id != self.store.current.event:
            return
        scr = self.scrambles.get(event_id)
        if scr:
            self.scramble_text.set_text(scr)
            self.preview.set_scramble(scr)
        else:
            self.scramble_text.set_text(self._scramble_wait_text or "Generazione scramble...", placeholder=True)
            self.preview.set_scramble(None)
        self.btn_last.setEnabled(self.scrambles.has_previous(event_id))

    def _on_scramble_status(self, text: str):
        self._scramble_wait_text = text
        if self.scrambles.current.get(self.store.current.event) is None:
            self.scramble_text.set_text(text or "Generazione scramble...", placeholder=True)
        self._update_status_line()

    def reroll(self):
        if self.timer.state in TIMING_STATES:
            return
        ev = self.store.current.event
        self.scrambles.next(ev)

    def previous_scramble(self):
        if self.timer.state in TIMING_STATES:
            return
        if not self.scrambles.previous(self.store.current.event):
            self.show_toast("Nessuno scramble precedente")

    def _scramble_clicked(self):
        act = self.settings["scramble_click"]
        if act == "copy":
            self._copy_scramble()
        elif act == "next":
            self.reroll()

    def _copy_scramble(self):
        scr = self.scrambles.current.get(self.store.current.event)
        if scr:
            QGuiApplication.clipboard().setText(scr)
            self.show_toast("Scramble copiato")

    def _scramble_menu(self, pos):
        m = QMenu(self)
        m.addAction("Copia scramble", self._copy_scramble)
        m.addAction("Nuovo scramble", self.reroll)
        m.addAction("Scramble precedente", self.previous_scramble)
        m.exec(self.scramble_text.mapToGlobal(pos))

    # ============================================================================== timer
    def _on_timer_display(self, text: str, color_key: str):
        color = self.settings.color(color_key)
        self.timer_display.set_text(text, color)
        glow = None
        if self.settings["timer_glow"] and color_key in GLOW_KEYS:
            glow = QColor(color)
            glow.setAlphaF(0.55)
        self.timer_display.set_glow(glow)
        if self.timer.state == RUNNING:
            # durante la solve il tempo grezzo coincide con quello del timer: con
            # "nascondi tutto tranne il timer" (o con la scritta "solve") non lo si ripete
            hide_raw = self.settings["hide_while_timing"] or self.settings["timer_update"] == "solve"
            self.timer_display.set_raw("" if hide_raw else text)

    def _on_timer_state(self, state: str):
        timing = state in TIMING_STATES
        if timing:
            self.record_banner.hide()
        hide = timing and self.settings["hide_while_timing"]
        for w in (self.left_scroll, self.right, self.scramble_bar, self.chips):
            w.setVisible(not hide)
        self.status_line.setVisible(not (hide and state == RUNNING))
        # il cubo sta accanto al tempo solo prima di partire
        self.stage.set_cube(visible=state not in NO_CUBE_STATES)
        self.preview.pause_spin(state in NO_SPIN_STATES)
        if state == RUNNING:
            self.central.setFocus()
        elif state in (IDLE, STOPPED):
            self._refresh_idle_text()
        if state == IDLE and self.timer.method != self.effective_method():
            self._configure_timer()             # Stackmat collegato o tolto durante la solve
        self._update_status_line()

    def _on_inspection_alert(self, sec: int):
        mode = self.settings["inspection_alert"]
        if mode == "none":
            return
        self.show_toast(f"{sec} secondi!", 1500)
        if mode == "beep":
            self.sounds.beep()
        elif mode == "voice":
            self.sounds.say("Otto secondi" if sec == 8 else "Dodici secondi")

    def _on_stackmat_status(self, code: str, text: str):
        self.stackmat_status = (code, text)
        self._set_stackmat_live(code == "ok" and self._stackmat_listening())
        self.sm_dot.setStyleSheet(f"background: {STACKMAT_STATUS_COLORS.get(code, '#777')}; border-radius: 5px;")
        self.sm_dot.setToolTip(f"Stackmat: {text}")
        self._update_status_line()
        if self._settings_dialog is not None:
            self._settings_dialog.stackmat_status(code, text)

    def _update_status_line(self):
        s = self.settings
        method = self.effective_method()
        st = self.timer.state
        parts = []
        if method == "stackmat":
            parts.append(f"Stackmat: {self.stackmat_status[1]}")
        elif method == "space" and st == IDLE:
            hold = float(s["hold_time"])
            if self.timer.inspection:
                parts.append("SPAZIO per iniziare l'ispezione")
            elif hold > 0:
                parts.append(f"Tieni premuto SPAZIO finché il tempo diventa verde ({hold:g} s), poi rilascia")
            else:
                parts.append("Premi e rilascia SPAZIO per partire")
        elif st in INSPECTION_STATES:
            parts.append("Ispezione: tieni premuto SPAZIO e rilascia per partire  ·  Esc annulla")
        elif st == RUNNING and method == "space":
            parts.append("Premi " + ("un tasto qualsiasi" if s["stop_key"] == "any" else "SPAZIO") + " per fermare")
        if self._scramble_wait_text:
            parts.append(self._scramble_wait_text)
        self.status_line.setText("   ·   ".join(parts))

    # ============================================================================== tastiera
    def eventFilter(self, obj, ev):
        t = ev.type()
        if t not in (QEvent.Type.KeyPress, QEvent.Type.KeyRelease) or not self.isActiveWindow():
            return False
        fw = QApplication.focusWidget()
        if obj is not fw and not (fw is None and obj is self):
            return False
        if QApplication.activeModalWidget() is not None or QApplication.activePopupWidget() is not None:
            return False
        key = ev.key()
        if self._embedded_view is not None:
            if t == QEvent.Type.KeyPress and not ev.isAutoRepeat():
                if key == Qt.Key.Key_Escape:
                    self._embedded_view.accept()
                    return True
                if key == Qt.Key.Key_F11:
                    self.set_view_fullscreen(not self.isFullScreen())
                    return True
            return False
        is_space = key == Qt.Key.Key_Space
        in_text = isinstance(fw, (QLineEdit, QPlainTextEdit, QTextEdit, QAbstractSpinBox))
        timing = self.timer.state in KEY_STATES
        if ev.isAutoRepeat():
            return timing or (is_space and not in_text and self.settings["input_method"] != "manual")
        if t == QEvent.Type.KeyPress:
            if self.timer.state == RUNNING:
                return self.timer.key_press(key, is_space)
            if key == Qt.Key.Key_Escape:
                if self.timer.cancel():
                    return True
                if in_text and fw is not self.manual_input:
                    self.central.setFocus()
                    return True
            if self._shortcut(ev):
                return True
            if in_text:
                return False
            if self._arrow_turn(ev):
                return True
            if self.settings["input_method"] == "manual":
                txt = ev.text()
                if txt and (txt.isdigit() or txt in ".,:+"):
                    self.manual_input.setFocus()
                    self.manual_input.insert(txt)
                    return True
                return False
            return self.timer.key_press(key, is_space)
        # rilascio
        if in_text and self.timer.state == IDLE:
            return False
        return self.timer.key_release(key, is_space)

    ARROWS = {Qt.Key.Key_Left: "left", Qt.Key.Key_Right: "right", Qt.Key.Key_Up: "up", Qt.Key.Key_Down: "down"}

    def _arrow_turn(self, ev) -> bool:
        """Frecce senza modificatori a timer fermo: girano l'anteprima 3D di una faccia."""
        direction = self.ARROWS.get(ev.key())
        if (direction is None or not self.settings["preview_arrows"] or self.timer.state != IDLE
                or ev.modifiers() & (Qt.KeyboardModifier.ControlModifier | Qt.KeyboardModifier.AltModifier
                                     | Qt.KeyboardModifier.ShiftModifier)
                or not self.preview.isVisible()):
            return False
        return self.preview.turn(direction)

    def _shortcut(self, ev) -> bool:
        mods = ev.modifiers()
        key = ev.key()
        ctrl = bool(mods & Qt.KeyboardModifier.ControlModifier)
        alt = bool(mods & Qt.KeyboardModifier.AltModifier)
        if ctrl and not alt:
            if key == Qt.Key.Key_1:
                self._detail_penalty(PEN_OK)
            elif key == Qt.Key.Key_2:
                self._detail_penalty(PEN_PLUS2)
            elif key == Qt.Key.Key_3:
                self._detail_penalty(PEN_DNF)
            elif key in (Qt.Key.Key_Delete, Qt.Key.Key_Backspace) and not isinstance(
                    QApplication.focusWidget(), (QLineEdit, QPlainTextEdit)):
                self.delete_solve(self.detail_index)
            elif key == Qt.Key.Key_Right:
                self.reroll()
            elif key == Qt.Key.Key_Left:
                self.previous_scramble()
            elif key == Qt.Key.Key_Comma:
                self.open_settings()
            elif key == Qt.Key.Key_N:
                self.new_session_dialog()
            elif key == Qt.Key.Key_G:
                self.open_chart()
            elif key == Qt.Key.Key_P:
                self.open_profile("records")
            elif key == Qt.Key.Key_D:
                self.open_profile("summary")
            else:
                return False
            return True
        if alt and not ctrl and key in (Qt.Key.Key_1, Qt.Key.Key_2):
            self.settings.set("input_method", METHODS[key - Qt.Key.Key_1][0])
            return True
        return False

    # ============================================================================== varie
    def _confirm(self, title: str, text: str, ok_text: str) -> bool:
        box = QMessageBox(self)
        box.setWindowTitle(title)
        box.setText(text)
        box.setIcon(QMessageBox.Icon.Warning)
        ok = box.addButton(ok_text, QMessageBox.ButtonRole.DestructiveRole)
        box.addButton("Annulla", QMessageBox.ButtonRole.RejectRole)
        box.setDefaultButton(ok)
        box.exec()
        return box.clickedButton() is ok

    def celebrate(self, text, kinds=None):
        """Riquadro dei record sotto lo scramble. Clic: quali record notificare."""
        self._celebration_kinds = list(kinds or [])
        self.record_banner.show_message(text, self.settings["colors"], float(self.settings["notification_seconds"]))

    def show_toast(self, text: str, ms: int = 2600):
        self.toast.show_text(text, self.settings["colors"], ms)

    def open_settings(self, page: str | None = None):
        if self.timer.state in TIMING_STATES:
            return
        from .settings_dialog import SettingsDialog
        if self._settings_dialog is None:
            self._settings_dialog = SettingsDialog(self)
            self._settings_dialog.setModal(True)
            self._settings_dialog.finished.connect(lambda _: self._settings_closed())
        if page:
            self._settings_dialog.show_page(page)
        self._settings_dialog.show()
        self._settings_dialog.raise_()
        self._settings_dialog.activateWindow()
        if self.stackmat.running:
            self._settings_dialog.stackmat_status(*self.stackmat_status)

    def _settings_closed(self):
        self._settings_dialog.deleteLater()
        self._settings_dialog = None
        self.central.setFocus()

    def open_chart(self):
        """Grafico grande, nella finestra principale o in una finestra separata."""
        if self.timer.state in TIMING_STATES:
            return
        from .session_chart import ChartWindow
        embedded = self.settings["large_view_mode"] == "embedded"
        win = ChartWindow(self, embedded=embedded)
        win.metrics_changed.connect(lambda m: self.settings.set("chart_metrics", m))
        win.trend_changed.connect(lambda on: self.settings.set("chart_trend", on))
        if embedded:
            win.solve_clicked.connect(lambda i: (self._return_to_timer(), self.show_detail(i)))
            self._show_embedded_view(win)
        else:
            win.solve_clicked.connect(self.show_detail)
            show_maximized(win, self.screen())
            win.exec()
            win.deleteLater()
            self.central.setFocus()

    def open_profile(self, page: str = "records"):
        if self.timer.state in TIMING_STATES:
            return
        from .profile import ProfileWindow
        embedded = self.settings["large_view_mode"] == "embedded"
        if embedded and isinstance(self._embedded_view, ProfileWindow):
            self._embedded_view.show_page(page)
            return
        win = ProfileWindow(self, page, embedded=embedded)
        if embedded:
            self._show_embedded_view(win)
        else:
            show_maximized(win, self.screen())
            win.exec()
            win.deleteLater()
            self.central.setFocus()

    def _show_embedded_view(self, view):
        """La vista occupa tutta la finestra, al posto delle tre colonne del timer."""
        if self._embedded_view is not None:
            self._return_to_timer()
        self._view_initial_state = self.windowState()
        host = Central()
        host.apply_settings(self.settings)
        layout = QVBoxLayout(host)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.addWidget(view)
        self._embedded_view = view
        self._embedded_host = host
        self.view_stack.addWidget(host)
        view.finished.connect(lambda _result, current=view: self._return_to_timer(current))
        self.view_stack.setCurrentWidget(host)
        self.setWindowTitle(f"{view.windowTitle()} · {APP_NAME}")
        view.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        view.setFocus()

    def _return_to_timer(self, current=None):
        view = self._embedded_view
        if view is None or (current is not None and current is not view):
            return
        initial_state = self._view_initial_state
        if initial_state & Qt.WindowState.WindowFullScreen:
            if not self.isFullScreen():
                show_full_screen(self, self.screen())
        elif initial_state & Qt.WindowState.WindowMaximized:
            if self.isFullScreen():
                self.set_view_fullscreen(False)
            if not self.isMaximized():
                self.showMaximized()
        elif self.isFullScreen():
            self.set_view_fullscreen(False)
        self._view_initial_state = None
        self._view_normal_geometry = None
        self._embedded_view = None
        host, self._embedded_host = self._embedded_host, None
        self.view_stack.setCurrentWidget(self.central)
        self.view_stack.removeWidget(host)
        host.deleteLater()
        self.setWindowTitle(APP_NAME)
        self.central.setFocus()

    def set_view_fullscreen(self, on: bool):
        """F11 della vista incorporata, ripristinando lo stato del timer all'uscita."""
        if self._embedded_view is None or self.isFullScreen() == on:
            return
        if on:
            self._view_normal_geometry = self.saveGeometry()
            show_full_screen(self, self.screen())
        else:
            self.showNormal()
            if self._view_normal_geometry is not None:
                self.restoreGeometry(self._view_normal_geometry)
            self._view_normal_geometry = None
        self._embedded_view.sync_fullscreen()

    def open_session_manager(self):
        if self.timer.state in TIMING_STATES:
            return
        from .session_manager import SessionManagerDialog
        dlg = SessionManagerDialog(self)
        dlg.exec()
        dlg.deleteLater()
        self.central.setFocus()

    def sessions_reordered(self):
        """Ordine o nomi delle sessioni cambiati dal gestore delle sessioni."""
        self._refresh_views()
        self._schedule_store_save()

    def reload_all(self):
        """Dopo un'importazione."""
        self._load_session(select_last=True)
        self._schedule_store_save()

    def _schedule_store_save(self, sid: str | None = None):
        """Salvataggio tra poco. `sid`: la sola sessione cambiata (None: tutte, per
        esempio con ordine, nomi o sessioni nuove); le altre restano già pronte in JSON."""
        self.store.mark_dirty(sid)
        self.data_revision += 1
        self._save_store_timer.start()

    def _save_store(self):
        self._save_future = self._save_pool.submit(self.store.write_snapshot, self.store.snapshot())
        self._save_future.add_done_callback(self._save_store_done)

    def _save_store_done(self, future):
        try:
            future.result()
        except OSError as e:
            self.save_error.emit(str(e))

    def _restore_geometry(self):
        g = self.settings["window_geometry"]
        if g:
            try:
                self.restoreGeometry(QByteArray.fromHex(g.encode()))
            except Exception:
                pass
        else:
            self.resize(1440, 860)
        left = int(self.settings["sidebar_width"])
        right = int(self.settings["detail_width"])
        self.splitter.setSizes([left, max(400, self.width() - left - right), right])

    def closeEvent(self, e):
        if self._embedded_view is not None:
            self._return_to_timer()
        self.settings.values["window_geometry"] = bytes(self.saveGeometry().toHex()).decode()
        sizes = self.splitter.sizes()
        if self.left.isVisible() and self.right.isVisible() and len(sizes) == 3:
            self.settings.values["sidebar_width"] = sizes[0]
            self.settings.values["detail_width"] = sizes[2]
        self._save_settings()
        self._save_store_timer.stop()
        self._save_pool.shutdown(wait=True)
        try:
            self.store.save()
        except OSError as e:
            self.show_toast(f"Errore di salvataggio: {e}", 5000)
        self.stackmat.shutdown()
        self.scrambles.shutdown()
        super().closeEvent(e)
        if self._restart:
            # dati e impostazioni sono già salvati: la nuova istanza li ritrova
            args = sys.argv[1:] if getattr(sys, "frozen", False) else [os.path.abspath(sys.argv[0]), *sys.argv[1:]]
            QProcess.startDetached(sys.executable, args)

    def show_when_painted(self, show):
        """Mostra la finestra (`show`: show o showMaximized) trasparente e la rende visibile
        solo dopo il primo disegno: Windows riempirebbe di bianco la finestra appena creata
        finché Qt non ha caricato i font e disegnato sfondo, grafici e cubo."""
        self.setWindowOpacity(0.0)
        self.central.on_painted = self._reveal
        show()
        QTimer.singleShot(2000, self._reveal)  # per sicurezza, se il disegno non arriva

    def _reveal(self):
        self.central.on_painted = None
        if self.windowOpacity() < 1.0:
            self.setWindowOpacity(1.0)

    def restart_app(self):
        """Chiude e riapre l'app: la scala dell'interfaccia si applica solo all'avvio."""
        if self.timer.state in TIMING_STATES:
            return
        self._restart = True
        self.close()

    def _place_toast(self, toast):
        # sopra le medie ao5/ao12, centrato nella colonna del timer
        x = (self.central.width() - toast.width()) // 2
        y = self.central.height() - toast.height() - 28
        if self.chips.isVisible():
            top = self.chips.mapTo(self.central, self.chips.rect().topLeft())
            cx = self.chips.mapTo(self.central, self.chips.rect().center()).x()
            x = cx - toast.width() // 2
            y = top.y() - toast.height() - 14
        toast.move(x, y)

    def resizeEvent(self, e):
        super().resizeEvent(e)
        self.toast.reposition()
        self.record_banner.reposition()

    def _place_celebration(self, banner):
        """Sotto lo scramble, centrato sulla colonna del timer."""
        bar = self.scramble_bar
        column = bar.parentWidget()
        width = max(260, min(650, column.width() - 40))
        banner.setFixedWidth(width)
        banner.adjustSize()
        bottom = bar.mapTo(self.central, bar.rect().bottomLeft()).y()
        center = column.mapTo(self.central, column.rect().center()).x()
        banner.move(center - width // 2, bottom + 10)

    def _celebration_menu(self, pos):
        banner = self.record_banner
        if not self._celebration_kinds:          # obiettivo completato: il clic lo chiude
            banner.hide()
            return
        s = self.settings
        m = QMenu(self)
        m.addSection("Notifica i record di")
        for kind in self._celebration_kinds:
            a = m.addAction("singolo" if kind == "single" else kind)
            a.setCheckable(True)
            a.setChecked(kind in s["notify_kinds"])
            a.toggled.connect(lambda on, k=kind: s.set(
                "notify_kinds", [x for x in s["notify_kinds"] if x != k] + ([k] if on else [])))
        m.addSeparator()
        only = m.addAction("Solo i record della sessione")
        only.setCheckable(True)
        only.setChecked(bool(s["notify_session_only"]))
        only.toggled.connect(lambda on: s.set("notify_session_only", on))
        m.addAction("Impostazioni delle notifiche...", lambda: (banner.hide(), self.open_settings("notify")))
        m.addAction("Chiudi", banner.hide)
        banner.pause()                          # resta aperto mentre si sceglie
        m.exec(pos)
        banner.resume(2000)

