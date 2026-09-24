"""Finestra principale."""

from __future__ import annotations

import math
import os
import sys
import time
from concurrent.futures import ThreadPoolExecutor

from PyQt6.QtCore import QByteArray, QEvent, QProcess, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QGuiApplication
from PyQt6.QtWidgets import (QAbstractSpinBox, QApplication, QComboBox, QDialog, QDialogButtonBox,
                             QFormLayout, QHBoxLayout, QInputDialog, QLabel, QLineEdit, QMainWindow, QMenu,
                             QMessageBox, QPlainTextEdit, QProgressDialog, QPushButton, QScrollArea, QSplitter,
                             QStackedWidget, QTextEdit, QToolButton, QVBoxLayout, QWidget)

from .. import APP_NAME
from ..analysis import phase_summary
from ..cases import CASES, SET_NAMES
from ..competition import ATTEMPTS, EXTRAS, CompetitionStore, challenge_code, new_challenge
from ..events import EVENT_ORDER, EVENTS, get_event
from ..model import KIND_NORMAL, KIND_PHASES, KIND_TRAINING, Solve, default_name_number, phase_matrix, session_name
from ..paths import cache_dir, scramble_file
from ..progress import goal_progress, record_hits
from ..puzzles.models import RECON_KINDS
from ..recon import analyze as analyze_recon
from ..stats import best_values, kind_size, trim_count
from ..timefmt import (PEN_DNF, PEN_OK, PEN_PLUS2, format_ms, format_solve, format_value, parse_manual,
                       parse_manual_phases, set_pct_decimals, truncate)
from ..undo import DeletedSolve, UndoStack
from .audio_input import STACKMAT_STATUS_COLORS, StackmatInput
from .background import BACKGROUND_KEYS, Central
from .charts import ChartTheme
from .icons import app_icon, event_icon, event_pixmap, ui_icon
from .modes import MODE_CHALLENGE, MODE_COMP, MODE_NORMAL, MODE_PHASES, MODE_TIPS, MODE_TRAINING, MODES, ModeBar
from .notices import RecordBanner, Toast
from .personal import Dashboard, PersonalData
from .phases import PhasesDialog, default_phases, phases_hint
from .puzzle_view import PuzzleView
from .scramble_manager import ScrambleManager
from .session_chart import build_series
from .session_panel import SessionPanel, rank_label, stat_kinds
from .solve_detail import SolveDetail
from .sounds import AlertSounds
from .stage import Segmented, TimerStage
from .theme import accent_text_color, build_stylesheet, is_dark, rgba
from .timer_controller import (HOLD, IDLE, INSPECT, INSPECT_HOLD, INSPECT_PENDING, INSPECT_READY, READY,
                               RUNNING, STOPPED, TIMING_STATES, TimerController)
from .training import CasePickerDialog, CaseQueue, session_case_means, training_face_colors
from .widgets import ClickChip, ScrambleText, TimerDisplay, show_full_screen, show_maximized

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
# ("notify_session_only" e "pb_rank_max" no: decidono le etichette PB, PB2... della lista)
QUIET_KEYS = {
    "input_method", "hold_time", "stop_key", "timer_update", "inspection", "inspection_alert",
    "hide_while_timing", "int_unit", *STACKMAT_KEYS,
    "timer_glow", "timer_font_family", "timer_font_weight", "timer_seven_segment", "timer_size",
    "scramble_font_max", "scramble_font_min", "scramble_bold", "scramble_align", "scramble_click",
    "preview_show", "preview_mode", "preview_size", "preview_spin", "preview_spin_speed",
    "preview_arrows", "preview_arrow_ms", "preview_arrow_pause", "preview_reset_after_solve",
    "bg_gradient", "bg_glow", "bg_image", "bg_image_opacity", "bg_image_mode", "puzzle_colors",
    "chart_metrics", "chart_trend", "ui_scale", "notify_records", "notify_goals",
    "notify_kinds", "notify_ever", "notify_day", "notify_week", "notify_month", "notification_seconds",
    "large_view_mode", "training_pick",
}
MODE_ICONS = {MODE_PHASES: "split", MODE_TRAINING: "target", MODE_COMP: "flag", MODE_CHALLENGE: "versus"}
PENALTY_ORDER = {PEN_OK: 0, PEN_PLUS2: 1, PEN_DNF: 2}


class MainWindow(QMainWindow):
    save_error = pyqtSignal(str)

    def __init__(self, settings, store):
        super().__init__()
        self.settings = settings
        self.store = store
        self.personal = PersonalData()
        self.comp_store = CompetitionStore()
        self.undo = UndoStack()
        self.case_queue = CaseQueue()
        self.round = None                          # gara o sfida in corso (RoundController)
        self._manual_insp: int | None = None       # manuale in gara: penalità dell'ispezione appena fatta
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
        self.solve_case = ""                        # caso della solve in corso (allenamento)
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
        self.btn_profile = QToolButton()
        self.btn_profile.setToolTip("Profilo: riepilogo, record, andamento, confronti tra periodi, attività "
                                    "(Ctrl+P; Ctrl+D apre il riepilogo)")
        self.btn_settings = QToolButton()
        self.btn_settings.setToolTip("Impostazioni (Ctrl+,)")
        for b in (self.btn_profile, self.btn_settings):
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
        cap = QLabel("MODALITÀ")
        cap.setProperty("heading", True)
        self.mode_combo = QComboBox()
        for i, (mode, label) in enumerate(MODES):
            self.mode_combo.addItem(label, mode)
            self.mode_combo.setItemData(i, MODE_TIPS[mode], Qt.ItemDataRole.ToolTipRole)
        self.left.controls.addSpacing(2)
        self.left.controls.addWidget(cap)
        self.left.controls.addWidget(self.mode_combo)
        self.left_scroll = QScrollArea()
        self.left_scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        self.left_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.left_scroll.setWidgetResizable(True)
        self.left_scroll.setMinimumWidth(260)
        self.left_scroll.setWidget(self.left)
        self.splitter.addWidget(self.left_scroll)

        # --- colonna centrale: scramble, cubo + tempo, medie
        center = QWidget()
        cl = QVBoxLayout(center)
        cl.setContentsMargins(0, 4, 0, 4)
        cl.setSpacing(6)
        self.mode_bar = ModeBar()
        cl.addWidget(self.mode_bar)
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
        self._manual_h = 0
        self.stage = TimerStage(self.timer_display, self.preview, self.preview_toggle, manual, self._fit_manual)
        cl.addWidget(self.stage, 1)

        self.chips = QWidget()
        ch = QHBoxLayout(self.chips)
        ch.setContentsMargins(0, 0, 0, 0)
        ch.setSpacing(10)
        ch.addStretch(1)
        self.chip_ao5 = ClickChip()
        self.chip_ao12 = ClickChip()
        for c, n in ((self.chip_ao5, 5), (self.chip_ao12, 12)):
            c.setProperty("statChip", True)
            c.setTextFormat(Qt.TextFormat.RichText)
            c.setToolTip(f"Clic: i tempi che compongono la ao{n} attuale")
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

        for w in (self.btn_settings, self.btn_profile, self.event_combo, self.mode_combo, self.btn_last,
                  self.btn_reroll):
            w.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self._chart_session = None                  # sessione mostrata nel grafico piccolo

    def _connect(self):
        self.btn_settings.clicked.connect(lambda: self.open_settings())
        self.btn_profile.clicked.connect(lambda: self.open_profile("records"))
        self.event_combo.activated.connect(lambda i: self.change_event(self.event_combo.itemData(i)))
        self.mode_combo.activated.connect(lambda i: self.change_mode(self.mode_combo.itemData(i)))
        self.chip_ao5.clicked.connect(lambda: self._chip_clicked(5))
        self.chip_ao12.clicked.connect(lambda: self._chip_clicked(12))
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
        self.left.history_requested.connect(self.open_history)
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
        self.detail.recon_box.textChanged.connect(self._recon_changed)
        self.detail.btn_replay.clicked.connect(self.open_replay)

        self.timer.display.connect(self._on_timer_display)
        self.timer.finished.connect(self._on_timer_finished)
        self.timer.started.connect(self._on_timer_started)
        self.timer.state_changed.connect(self._on_timer_state)
        self.timer.alert.connect(self._on_inspection_alert)
        self.timer.inspection_done.connect(self._on_manual_inspection)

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

        set_pct_decimals(bool(self.settings["pct_decimals"]))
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
        self.preview.set_puzzle(self.current_event().puzzle)
        self.preview.set_colors(self.preview_colors(), self.settings.puzzle_color("puzzle_body"))
        self.stage.set_cube(toggle=self.preview.has_3d)

    def preview_colors(self) -> list[str]:
        """Colori del puzzle: nell'allenamento dei casi con il giallo sopra."""
        if self.store.current.kind == KIND_TRAINING:
            return training_face_colors(self.settings)
        return self.settings.puzzle_face_colors(self.current_event().puzzle)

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
        session = self.store.current
        # in gara l'ispezione è obbligatoria (tranne che per il blindfolded) e non ci sono fasi
        inspection = not ev.blind and (self.round is not None or bool(s["inspection"]))
        phases = len(session.phases) if session.kind == KIND_PHASES and self.round is None else 1
        self.timer.configure(self.effective_method(), s["hold_time"], s["stop_key"], s["timer_update"],
                             s["millis"], inspection, s["decimal_sep"], phases)
        # inserimento manuale: nelle sessioni a fasi si scrive la durata di ogni fase ("1.82 " per fase)
        self.stage.set_manual_chars(5 * phases - 1 if phases > 1 else 7)
        if phases > 1:
            self.manual_input.setPlaceholderText(" ".join(session.phases))
            self.manual_input.setToolTip("Invio per registrare  ·  la durata di ogni fase, separate da uno spazio "
                                         "(1.82 5.20 2.10 3.05)  ·  '+' finale = +2  ·  'dnf' = DNF")
        else:
            self.manual_input.setPlaceholderText("tempo")
            self.manual_input.setToolTip("Invio per registrare  ·  1234 = 12.34  ·  '+' finale = +2 già compreso "
                                         "(16.48+ = 14.48 sul timer)  ·  'dnf' = DNF")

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
        self._refresh_scramble()
        if select_last or self.detail_index is None or self.detail_index >= len(s.solves):
            self.detail_index = len(s.solves) - 1 if s.solves else None
        self._refresh_views()

    # -- modalità: tipo della sessione aperta, oppure gara o sfida in corso ---------------------
    def current_mode(self) -> str:
        if self.round is not None:
            return MODE_CHALLENGE if self.round.challenge else MODE_COMP
        return {KIND_PHASES: MODE_PHASES, KIND_TRAINING: MODE_TRAINING}.get(self.store.current.kind, MODE_NORMAL)

    def current_case(self) -> str | None:
        s = self.store.current
        if s.kind != KIND_TRAINING or self.round is not None:
            return None
        return self.case_queue.case_for(s, self.settings["training_pick"])

    def current_channel(self) -> str | None:
        """Da dove arrivano gli scramble: l'evento o il caso dell'allenamento (None in gara)."""
        if self.round is not None:
            return None
        if self.store.current.kind == KIND_TRAINING:
            case = self.current_case()
            return f"case:{case}" if case else None
        return self.store.current.event

    def current_scramble(self) -> str | None:
        if self.round is not None:
            return self.round.current_scramble()
        ch = self.current_channel()
        return self.scrambles.get(ch) if ch else None

    def _refresh_scramble(self):
        """Canale degli scramble da servire per primo (e i prossimi casi), poi lo scramble."""
        ch = self.current_channel()
        if ch:
            self.scrambles.set_priority(ch)
        s = self.store.current
        if s.kind == KIND_TRAINING:
            for case in self.case_queue.upcoming(s, self.settings["training_pick"]):
                self.scrambles.prefetch(f"case:{case}")
        self._show_scramble()

    def _show_scramble(self):
        scr = self.current_scramble()
        if scr:
            self.scramble_text.set_text(scr)
            self.preview.set_scramble(scr)
        else:
            s = self.store.current
            if s.kind == KIND_TRAINING and not s.training.get("cases"):
                text = "Scegli i casi da allenare"
            else:
                text = self._scramble_wait_text or "Generazione scramble..."
            self.scramble_text.set_text(text, placeholder=True)
            self.preview.set_scramble(None)
        ch = self.current_channel()
        self.btn_last.setEnabled(bool(ch) and self.store.current.kind != KIND_TRAINING
                                 and self.scrambles.has_previous(ch))
        self.btn_reroll.setEnabled(self.round is None)

    def _sync_mode_combo(self):
        self.mode_combo.setCurrentIndex(self.mode_combo.findData(self.current_mode()))

    def change_mode(self, mode: str):
        """Tendina della modalità: apre la sessione di quel tipo per l'evento, o una gara/sfida."""
        if self.timer.state in TIMING_STATES or mode == self.current_mode():
            self._sync_mode_combo()
            return
        if self.round is not None and not self.abandon_round():
            self._sync_mode_combo()
            return
        event = self.store.current.event
        if mode == MODE_COMP:
            self.start_competition()
        elif mode == MODE_CHALLENGE:
            self.open_challenge()
        elif mode == MODE_NORMAL:
            self._open_session(event, KIND_NORMAL)
        elif mode == MODE_PHASES:
            self._open_session(event, KIND_PHASES)
        elif not get_event(event).training:
            self.show_toast("L'allenamento dei casi c'è per 3x3, 3x3 One-Handed (OLL, PLL) e 2x2 (CLL)", 4000)
        else:
            self._open_session(event, KIND_TRAINING)
        self._sync_mode_combo()

    def _open_session(self, event: str, kind: str) -> bool:
        """Apre la sessione di quel tipo usata più di recente (la crea se non c'è; per
        l'allenamento chiede prima i casi). Cambiando evento durante l'allenamento si resta
        sullo stesso gruppo di casi, se c'è. False se l'utente annulla."""
        cur = self.store.current
        training_set = None
        if kind == KIND_TRAINING and cur.training.get("set") in get_event(event).training:
            training_set = cur.training["set"]
        target = self.store.session_for_event(event, kind, training_set)
        if target is None:
            if kind == KIND_TRAINING:
                chosen = self._pick_cases(event, training_set or get_event(event).training[0], [])
                if chosen is None:
                    return False
                training_set, cases = chosen
                target = self.store.session_for_event(event, KIND_TRAINING, training_set)
                if target is None:
                    target = self.store.new_session(event, kind=KIND_TRAINING,
                                                    training={"set": training_set, "cases": cases})
                target.training["cases"] = cases
            elif kind == KIND_PHASES:
                target = self.store.new_session(event, kind=KIND_PHASES, phases=default_phases(event))
                self.show_toast(f"Creata la sessione “{target.name}”: una pressione per fase")
            else:
                target = self.store.new_session(event)
                self.show_toast(f"Creata la sessione “{target.name}”")
        self.store.current_id = target.id
        self.store.touch()
        self._load_session(select_last=True)
        self._schedule_store_save()
        return True

    def _pick_cases(self, event: str, set_: str, selected: list[str]) -> tuple[str, list[str]] | None:
        """Finestra dei casi: (gruppo di casi, casi scelti) o None."""
        ev = get_event(event)
        stats = {}
        for st in ev.training:
            session = self.store.session_for_event(event, KIND_TRAINING, st)
            if session is not None:
                session.ensure_stats(self.settings["millis"])
                stats[st] = session_case_means(session)
        dlg = CasePickerDialog(self, ev, set_, selected, stats, training_face_colors(self.settings),
                               self.settings.puzzle_color("puzzle_body"))
        ok = dlg.exec()
        self.central.setFocus()
        return (dlg.set_, dlg.selection()) if ok else None

    def edit_cases(self):
        s = self.store.current
        chosen = self._pick_cases(s.event, s.training.get("set"), s.training.get("cases", []))
        if chosen is None:
            return
        set_, cases = chosen
        if set_ != s.training.get("set"):
            target = self.store.session_for_event(s.event, KIND_TRAINING, set_)
            if target is None:
                target = self.store.new_session(s.event, kind=KIND_TRAINING, training={"set": set_, "cases": cases})
            target.training["cases"] = cases
            self.store.current_id = target.id
            s = target
        else:
            s.training["cases"] = cases
        self.case_queue.reset(s.id)
        self._load_session(select_last=True)
        self._schedule_store_save(s.id)

    def edit_phases(self):
        s = self.store.current
        dlg = PhasesDialog(self, s.event, s.phases, locked_count=bool(s.solves))
        if dlg.exec():
            s.phases = dlg.names()
            self._configure_timer()
            self._refresh_views()
            self._schedule_store_save(s.id)
        self.central.setFocus()

    def _refresh_mode_bar(self):
        mode = self.current_mode()
        s = self.store.current
        muted = self.settings.color("text_muted")
        if mode == MODE_NORMAL:
            self.mode_bar.hide()
            return
        icon = ui_icon(MODE_ICONS[mode], self.settings.color("accent"))
        if mode == MODE_PHASES:
            self.mode_bar.show_mode(icon, f"<b>Tempi divisi</b>  ·  {phases_hint(s.phases)}  ·  "
                                          f"<span style='color:{muted}'>una pressione per fase, l'ultima ferma "
                                          "il timer</span>", [("Fasi...", self.edit_phases)])
        elif mode == MODE_TRAINING:
            n = len(s.training.get("cases", []))
            text = (f"<b>Allenamento {SET_NAMES.get(s.training.get('set'), '')}</b>  ·  "
                    f"{n} {'caso' if n == 1 else 'casi'}  ·  <span style='color:{muted}'>giallo sopra, verde "
                    "davanti</span>")
            last = s.solves[-1] if s.solves else None
            if last is not None and last.case in CASES and self.timer.state not in TIMING_STATES:
                time_text = format_solve(last.raw, last.penalty, self.settings["millis"], self.settings["decimal_sep"])
                text += f"  ·  ultimo: <b>{CASES[last.case].name}</b> {time_text}"
            self.mode_bar.show_mode(icon, text, [("Scegli i casi...", self.edit_cases)])
        else:
            self.mode_bar.show_mode(icon, self.round.info_html(self.format_time),
                                    [("Abbandona", self.abandon_round)])

    def format_time(self, v: float) -> str:
        return format_value(v, self.settings["millis"], self.settings["decimal_sep"])

    def _rank_tops(self) -> dict:
        """Migliori valori (classifica dei PB) dove si confrontano le solve della sessione: la
        sessione stessa (sessioni a fasi, o con "solo i record della sessione") oppure tutte le
        sessioni normali dell'evento. Niente classifica nell'allenamento dei casi."""
        s = self.store.current
        if s.kind == KIND_TRAINING:
            return {}
        millis = self.settings["millis"]
        if s.kind == KIND_PHASES or self.settings["notify_session_only"]:
            scope = [s]
        else:
            scope = [x for x in self.store.sessions if x.event == s.event and x.is_normal]
        n = int(self.settings["pb_rank_max"])
        return {k: best_values([x.ensure_stats(millis).series(k) for x in scope], n) for k in ("single", "ao5", "ao12")}

    def _refresh_views(self, *, refresh_dashboard=True, refresh_model=True):
        if refresh_dashboard:
            self.dashboard.refresh()
        s = self.store.current
        s_colors = self.settings.icon_colors()
        # solo le sessioni dell'evento e del tipo correnti: evento e modalità si scelgono sopra
        same = [x for x in self.store.sessions if x.event == s.event and x.kind == s.kind]
        self.left.model.set_rank_tops(self._rank_tops())
        self.left.set_sessions(same, self.store.current_id, s_colors)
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
        self.left.phase_panel.setVisible(s.kind == KIND_PHASES)
        if s.kind == KIND_PHASES:
            self.left.phase_table.update_phases(s.phases, phase_summary(phase_matrix(s), s.stats.vals, millis),
                                                millis, sep)
        self.left.case_panel.setVisible(s.kind == KIND_TRAINING)
        if s.kind == KIND_TRAINING:
            self.left.case_table.update_cases(s, millis, sep)
        self._refresh_mode_bar()
        self._sync_mode_combo()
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
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        if i is None or not (0 <= i < len(s.solves)):
            self.detail.show_solve(None, None, "", False, ".")
            self.detail.set_tags([], "", "")
            self.detail.phase_bar.set_phases([], None, str, "")
            self.detail.set_recon(False, "", False)
            self.left.select_solve(None)
            return
        solve = s.solves[i]
        self.detail.show_solve(solve, i + 1, get_event(s.event).name, millis, sep,
                               is_last=(i == len(s.solves) - 1))
        # posizione attuale nella classifica dei PB (PB, PB2...) e caso dell'allenamento
        model = self.left.model
        tags = [f"{rank_label(r)} {'singolo' if k == 'single' else k}"
                for k in ("single", "ao5", "ao12") if (r := model.rank_of(k, i))]
        if solve.case in CASES:
            tags.append(CASES[solve.case].name)
        self.detail.set_tags(tags, self.settings.color("pb"), rgba(self.settings.color("pb"), 0.16))
        self.detail.phase_bar.set_phases(s.phases if s.kind == KIND_PHASES else [], solve.splits,
                                         lambda v: format_ms(int(v), millis, sep), self.settings.color("text"))
        self._refresh_recon_info()
        self.left.select_solve(i)

    def _refresh_recon_info(self):
        """Mosse, TPS e controllo della ricostruzione della solve mostrata."""
        s = self.store.current
        i = self.detail_index
        kind = get_event(s.event).puzzle
        if i is None or not (0 <= i < len(s.solves)) or kind not in RECON_KINDS:
            self.detail.set_recon(False, "", False)
            return
        solve = s.solves[i]
        info = analyze_recon(kind, solve.scramble, solve.recon, solve.raw, solve.splits)
        bad = ChartTheme(self.settings["colors"]).bad.name()
        if info.error:
            html = f"<span style='color:{bad}'>{info.error}</span>"
        elif not info.alg.moves:
            html = ""
        else:
            tps = f"{info.tps:.2f}".replace(".", ",")
            html = f"<b>{info.stm}</b> mosse (STM)  ·  <b>{tps}</b> TPS"
            if not info.solved:
                html += f"  ·  <span style='color:{bad}'>non risolve lo scramble</span>"
            parts = []
            for comment, n, line_tps in info.lines:
                label = comment or "riga"
                parts.append(f"{label}: {n}" + (f" ({line_tps:.2f} TPS)".replace(".", ",") if line_tps else ""))
            if len(parts) > 1:
                html += "<br>" + "  ·  ".join(parts)
        self.detail.set_recon(True, html, bool(info.alg.moves) and not info.error)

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
        if self.timer.state in TIMING_STATES or sid == self.store.current_id or self.round is not None:
            return
        if self.store.find(sid) is None:
            return
        self.store.current_id = sid
        self.store.touch()
        self._load_session(select_last=True)
        self._schedule_store_save()

    def change_event(self, event_id: str):
        """Cambio evento: una sessione non mescola mai puzzle diversi. Si resta nella stessa
        modalità (tempi divisi, allenamento) se l'evento la prevede."""
        cur = self.store.current
        if event_id == cur.event or self.round is not None:
            return
        if cur.kind == KIND_PHASES or (cur.kind == KIND_TRAINING and get_event(event_id).training):
            if not self._open_session(event_id, cur.kind):
                idx = self.event_combo.findData(cur.event)
                self.event_combo.setCurrentIndex(idx)
            return
        target = self.store.session_for_event(event_id)
        if target is not None:
            self.store.current_id = target.id
        elif not cur.solves and cur.is_normal:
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
        """Nuova sessione del tipo di quella aperta (normale, a fasi, di allenamento)."""
        if self.round is not None:
            return
        cur = self.store.current
        kind = cur.kind
        dlg = QDialog(self)
        dlg.setWindowTitle({KIND_PHASES: "Nuova sessione a fasi",
                            KIND_TRAINING: "Nuova sessione di allenamento"}.get(kind, "Nuova sessione"))
        form = QFormLayout(dlg)
        form.setContentsMargins(18, 18, 18, 18)
        form.setSpacing(10)
        combo = QComboBox()
        combo.setIconSize(QSize(20, 20))
        cols = self.settings.icon_colors()
        for eid in EVENT_ORDER:
            combo.addItem(event_icon(eid, cols), EVENTS[eid].name, eid)
        if kind == KIND_TRAINING:
            for i in range(combo.count()):
                combo.model().item(i).setEnabled(bool(EVENTS[combo.itemData(i)].training))
        combo.setCurrentIndex(combo.findData(cur.event))

        def training_set(event):
            ev = get_event(event)
            return cur.training.get("set") if cur.training.get("set") in ev.training else (ev.training or ("",))[0]

        name = QLineEdit(self.store.default_name(cur.event, kind, training_set(cur.event)))
        combo.currentIndexChanged.connect(
            lambda i: name.setText(self.store.default_name(combo.itemData(i), kind, training_set(combo.itemData(i)))))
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
            event = combo.currentData()
            if kind == KIND_PHASES:
                self.store.new_session(event, nm, KIND_PHASES, phases=default_phases(event))
            elif kind == KIND_TRAINING:
                set_ = training_set(event)
                cases = list(cur.training.get("cases", [])) if set_ == cur.training.get("set") else []
                if not cases:
                    chosen = self._pick_cases(event, set_, [])
                    if chosen is None:
                        return
                    set_, cases = chosen
                self.store.new_session(event, nm, KIND_TRAINING, training={"set": set_, "cases": cases})
            else:
                self.store.new_session(event, nm)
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
            # si resta sullo stesso evento e nella stessa modalità, se c'è un'altra sessione
            target = self.store.session_for_event(s.event, s.kind) or self.store.session_for_event(s.event)
            if target is not None:
                self.store.current_id = target.id
            self._load_session(select_last=True)
            self._schedule_store_save()
            self.show_toast("Sessione eliminata")
        self.central.setFocus()

    # ============================================================================== solve
    def _on_timer_started(self):
        self.solve_scramble = self.current_scramble() or ""
        self.solve_case = self.current_case() or ""

    def _on_timer_finished(self, raw_ms: int, penalty: int, splits):
        if self.round is not None:
            self._round_attempt(raw_ms, penalty)
            return
        self.add_solve(raw_ms, penalty, self.solve_scramble, splits, self.solve_case)

    def add_solve(self, raw_ms: int, penalty: int, scramble: str, splits: list[int] | None = None, case: str = ""):
        first_today = not self.dashboard.has_solves_today()
        s = self.store.current
        if s.kind != KIND_PHASES or not splits or len(splits) != len(s.phases):
            splits = None
        solve = Solve(raw=int(raw_ms), penalty=penalty, scramble=scramble, splits=splits,
                      case=case if s.kind == KIND_TRAINING else "")
        model = self.left.model
        incremental = model.session is s
        if incremental:
            model.begin_append()
        s.add_solve(solve)
        if incremental:
            model.end_append()
        else:
            model.set_session(s)
        hits = self._record_hits(s) if self.settings["notify_records"] and s.kind != KIND_TRAINING else []
        self.dashboard.solve_added(solve)
        reached = self._check_goals()
        # record e obiettivi raggiunti con questa solve: un solo riquadro
        lines = [m for _, m in hits]
        if reached and self.settings["notify_goals"]:
            lines.append("Obiettivo raggiunto!\n" + "\n".join(g["text"] for g in reached))
        if lines:
            # i tipi citati: con un clic sul riquadro si possono togliere dalle notifiche
            self.celebrate("\n".join(lines), [k for k, _ in hits])
        self.dashboard.refresh(celebrate=first_today)
        if self.settings["preview_reset_after_solve"]:
            self.preview.reset_view(animate=True)   # verde davanti, bianco sopra
        self.detail_index = len(s.solves) - 1
        self._next_scramble(s)
        self._refresh_views(refresh_dashboard=False, refresh_model=False)
        self._schedule_store_save(s.id)

    def _next_scramble(self, session):
        """Dopo una solve: il prossimo scramble dell'evento, o il prossimo caso dell'allenamento."""
        if session.kind != KIND_TRAINING:
            self.scrambles.next(session.event)
            return
        case = self.case_queue.current.get(session.id)
        if case:
            self.scrambles.next(f"case:{case}", record_history=False)
        self.case_queue.advance(session, self.settings["training_pick"])
        self._refresh_scramble()

    def _record_hits(self, session) -> list[tuple[str, str]]:
        """Record di sempre (classifica fino a PBn), del giorno, della settimana e del mese:
        nelle sessioni a fasi solo rispetto alla sessione stessa."""
        s = self.settings
        periods = [k for k in ("ever", "day", "week", "month") if s["notify_" + k]]
        only_session = s["notify_session_only"] or session.kind == KIND_PHASES
        pool = [session] if only_session else [x for x in self.store.sessions if x.is_normal]
        return record_hits(pool, session, list(s["notify_kinds"]), periods,
                           ever_label=" della sessione" if only_session else "", rank_max=int(s["pb_rank_max"]))

    def _check_goals(self) -> list[dict]:
        """Obiettivi misurabili raggiunti con l'ultima solve: segnati come completati."""
        millis = self.settings["millis"]
        now = time.time()
        reached = []
        for goal in self.personal.data["goals"]:
            if goal.get("done") or goal.get("kind", "text") == "text" or now > goal["deadline"]:
                continue
            progress = goal_progress(goal, self.store.sessions, millis)
            if progress and progress["reached"]:
                goal.update(done=True, completed=now)
                reached.append(goal)
        if reached:
            try:
                self.personal.save()
            except OSError as e:
                self.show_toast(f"Errore di salvataggio: {e}", 5000)
        return reached

    def _manual_submit(self):
        text = self.manual_input.text()
        s = self.store.current
        unit = self.settings["int_unit"]
        splits = None
        if s.kind == KIND_PHASES and self.round is None:
            res = parse_manual_phases(text, len(s.phases), unit)
            if res is not None:
                raw, pen, splits = res
                res = raw, pen
        else:
            res = parse_manual(text, unit)
        if res is None:
            self._set_manual_invalid(True)
            t = text.strip()
            # "1.50+": il tempo sarebbe valido, ma non può comprendere i 2 secondi del +2
            short = t.endswith("+") and parse_manual(t[:-1], unit) is not None
            if s.kind == KIND_PHASES and self.round is None:
                self.show_toast(f"Scrivi {len(s.phases)} tempi, uno per fase, separati da uno spazio")
            else:
                self.show_toast("Con il +2 il tempo deve superare 2 secondi" if short else "Tempo non valido")
            return
        raw, pen = res
        self.manual_input.clear()
        if self._manual_insp is not None:              # penalità dell'ispezione fatta con l'app
            pen = max(pen, self._manual_insp, key=PENALTY_ORDER.get)
            self._manual_insp = None
        if self.round is not None:
            self._round_attempt(raw, pen)
            return
        self.add_solve(raw, pen, self.current_scramble() or "", splits, self.current_case() or "")

    def _on_manual_inspection(self, penalty: int):
        """Manuale con l'ispezione: finita alla partenza; il tempo si scrive dopo."""
        self._manual_insp = penalty
        note = {PEN_PLUS2: " (ispezione oltre 15 s: +2)", PEN_DNF: " (ispezione oltre 17 s: DNF)"}.get(penalty, "")
        self.show_toast("In corso: scrivi il tempo quando hai finito" + note, 3500)
        self.manual_input.setFocus()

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
        """Elimina subito, senza conferma: l'avviso offre "Annulla" (anche Ctrl+Z)."""
        s = self.store.current
        if index is None or not (0 <= index < len(s.solves)):
            return
        self.undo.push(DeletedSolve(s.id, index, s.solves[index]))
        s.delete_solve(index)
        self.detail_index = len(s.solves) - 1 if s.solves else None
        self._solves_changed(s)
        self.show_toast("Solve eliminata", 5000, ("Annulla", self.undo_delete))
        self.central.setFocus()

    def undo_delete(self):
        action = self.undo.undo()
        if action is None:
            self.show_toast("Niente da annullare")
            return
        session = self.store.find(action.session_id)
        if session is None:
            self.show_toast("La sessione di quella solve non c'è più")
            return
        index = min(action.index, len(session.solves))
        session.insert_solve(index, action.solve)
        if session is self.store.current:
            self.detail_index = index
        self._solves_changed(session)
        self.show_toast("Solve rimessa" + ("" if session is self.store.current else f" in “{session.name}”"),
                        3000, ("Rifai", self.redo_delete))

    def redo_delete(self):
        action = self.undo.redo()
        session = self.store.find(action.session_id) if action else None
        index = next((i for i, x in enumerate(session.solves) if x is action.solve), None) if session else None
        if index is None:
            self.show_toast("Niente da rifare")
            return
        session.delete_solve(index)
        if session is self.store.current:
            self.detail_index = len(session.solves) - 1 if session.solves else None
        self._solves_changed(session)
        self.show_toast("Solve eliminata di nuovo", 3000, ("Annulla", self.undo_delete))

    def _solves_changed(self, session):
        """Solve aggiunte o tolte (non in coda): viste aggiornate e salvataggio."""
        if session is self.store.current:
            self.left.model.set_session(session)
            self._refresh_views(refresh_model=False)
        self._schedule_store_save(session.id)

    def _comment_changed(self):
        if self.detail._loading or self.detail_index is None:
            return
        s = self.store.current
        if 0 <= self.detail_index < len(s.solves):
            s.solves[self.detail_index].comment = self.detail.comment_box.toPlainText()
            self.left.model.dataChanged.emit(self.left.model.index(0, 1),
                                             self.left.model.index(self.left.model.rowCount() - 1, 1))
            self._schedule_store_save(s.id)

    def _recon_changed(self):
        if self.detail._loading or self.detail_index is None:
            return
        s = self.store.current
        if 0 <= self.detail_index < len(s.solves):
            s.solves[self.detail_index].recon = self.detail.recon_box.toPlainText()
            self._refresh_recon_info()
            self._schedule_store_save(s.id)

    def open_replay(self):
        s = self.store.current
        i = self.detail_index
        if i is None or not (0 <= i < len(s.solves)):
            return
        from .replay import ReplayWindow
        solve = s.solves[i]
        kind = get_event(s.event).puzzle
        info = analyze_recon(kind, solve.scramble, solve.recon, solve.raw, solve.splits)
        if info.error or not info.alg.moves:
            return
        time_text = format_solve(solve.raw, solve.penalty, self.settings["millis"], self.settings["decimal_sep"])
        ReplayWindow(self, kind, solve.scramble, info.alg, info.tps, self.preview_colors(),
                     self.settings.puzzle_color("puzzle_body"), self.settings.color("text_muted"),
                     f"solve #{i + 1} · {time_text}").exec()
        self.central.setFocus()

    def _chip_clicked(self, n: int):
        s = self.store.current
        self.show_average_at(f"ao{n}", len(s.solves) - 1, "attuale")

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
    def _on_scramble_changed(self, channel: str):
        if channel == self.current_channel():
            self._show_scramble()

    def _on_scramble_status(self, text: str):
        self._scramble_wait_text = text
        if self.current_scramble() is None:
            self._show_scramble()
        self._update_status_line()

    def reroll(self):
        """Nuovo scramble; nell'allenamento dei casi il caso successivo."""
        if self.timer.state in TIMING_STATES or self.round is not None:
            return
        s = self.store.current
        if s.kind == KIND_TRAINING:
            self._next_scramble(s)
            return
        self.scrambles.next(s.event)

    def previous_scramble(self):
        if self.timer.state in TIMING_STATES or self.round is not None:
            return
        s = self.store.current
        if s.kind == KIND_TRAINING or not self.scrambles.previous(s.event):
            self.show_toast("Nessuno scramble precedente")

    def _scramble_clicked(self):
        act = self.settings["scramble_click"]
        if act == "copy":
            self._copy_scramble()
        elif act == "next":
            self.reroll()

    def _copy_scramble(self):
        scr = self.current_scramble()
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
        if self.settings["input_method"] == "manual":
            # manuale con l'ispezione della gara: il conto alla rovescia al posto della casella
            self.stage.set_mode("display" if state in INSPECTION_STATES else "manual")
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
        elif method == "manual" and self.timer.inspection and st == IDLE:
            parts.append("SPAZIO per l'ispezione, SPAZIO di nuovo quando parti, poi scrivi il tempo")
        elif method == "space" and st == IDLE:
            hold = float(s["hold_time"])
            if self.timer.inspection:
                parts.append("SPAZIO per iniziare l'ispezione")
            elif hold > 0:
                parts.append(f"Tieni premuto SPAZIO finché il tempo diventa verde ({hold:g} s), poi rilascia")
            else:
                parts.append("Premi e rilascia SPAZIO per partire")
        elif st in INSPECTION_STATES:
            parts.append("Ispezione: SPAZIO quando parti  ·  Esc annulla" if method == "manual" else
                         "Ispezione: tieni premuto SPAZIO e rilascia per partire  ·  Esc annulla")
        elif st == RUNNING and method == "space":
            key = "un tasto qualsiasi" if s["stop_key"] == "any" else "SPAZIO"
            if self.timer.phases > 1:
                parts.append(f"Premi {key} alla fine di ogni fase: l'ultima pressione ferma il timer")
            else:
                parts.append(f"Premi {key} per fermare")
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
            if is_space and self.settings["input_method"] == "manual" and self.timer.inspection \
                    and fw in (None, self, self.manual_input, self.central):
                # manuale in gara: SPAZIO avvia l'ispezione e segna la partenza
                return self.timer.key_press(key, True)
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
        # nelle caselle di testo Ctrl+Z e Ctrl+Y restano quelli del testo
        editing = isinstance(QApplication.focusWidget(), (QLineEdit, QPlainTextEdit, QTextEdit))
        if ctrl and not alt:
            if key == Qt.Key.Key_Z and not editing:
                self.undo_delete()
            elif key == Qt.Key.Key_Y and not editing:
                self.redo_delete()
            elif key == Qt.Key.Key_F:
                self.left.search.setFocus()
                self.left.search.selectAll()
            elif key == Qt.Key.Key_1:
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

    def show_toast(self, text: str, ms: int = 2600, action: tuple[str, object] | None = None):
        self.toast.show_text(text, self.settings["colors"], ms, action)

    # ============================================================================== gara e sfide
    def _event_pb(self, event: str, kind: str) -> float:
        """Record dell'evento nelle sessioni normali (obiettivo proposto in gara)."""
        millis = self.settings["millis"]
        best = math.inf
        for x in self.store.sessions:
            if x.event == event and x.is_normal:
                best = min(best, x.ensure_stats(millis).best(kind)[0] if x.solves else math.inf)
        return best if math.isfinite(best) else math.nan

    def start_competition(self, challenge: dict | None = None):
        """Prepara la gara (o la sfida): cutoff, tempo limite, nomi; poi gli scramble."""
        from .competition import CompetitionSetupDialog
        event = challenge["e"] if challenge else self.store.current.event
        if event != self.store.current.event or not self.store.current.is_normal:
            self._open_session(event, KIND_NORMAL)
        ev = get_event(event)
        target_hint = self._event_pb(event, "ao5" if ev.comp_format == "ao5" else "single")
        dlg = CompetitionSetupDialog(self, event, self.comp_store, self.personal.data.get("name", ""), target_hint,
                                     challenge)
        if not dlg.exec():
            self._sync_mode_combo()
            self.central.setFocus()
            return
        values = dlg.values
        if challenge:
            self._begin_round(event, challenge["s"], challenge["x"], values, challenge)
            return
        n = ATTEMPTS[ev.comp_format]
        scr = self._reserve_scrambles(event, n + EXTRAS)
        if scr is None:
            self._sync_mode_combo()
            self.central.setFocus()
            return
        self._begin_round(event, scr[:n], scr[n:], values, None)

    def _reserve_scrambles(self, event: str, n: int) -> list[str] | None:
        """`n` scramble nuovi per una gara o una sfida. Se non sono già pronti si aspetta in una
        finestrella modale (timer, evento e modalità restano fermi); None se l'utente annulla."""
        got, box = [], None

        def ready(scr):
            got.append(scr)
            if box is not None:
                box.accept()

        self.scrambles.reserve(event, n, ready)
        if not got:
            box = QProgressDialog("Preparazione degli scramble...", "Annulla", 0, 0, self)
            box.setWindowTitle(get_event(event).name)
            box.exec()
            box.deleteLater()
        if not got:
            self.scrambles.cancel_reservations()
            return None
        return got[0]

    def _begin_round(self, event: str, scrambles: list[str], extras: list[str], values: dict, challenge):
        from .competition import RoundController
        self.round = RoundController(event, scrambles, extras, values["cutoff"], values["limit"], values["name"],
                                     values["round_name"], values["competitor"], values["target"], challenge, self)
        self.round.changed.connect(self._round_changed)
        self._set_round_ui(True)
        self.show_toast(("Sfida" if challenge else "Gara") + " iniziata: tentativo 1", 3000)

    def _set_round_ui(self, active: bool):
        """In gara evento e sessione restano fissi; il timer ha l'ispezione obbligatoria."""
        self._manual_insp = None
        self.event_combo.setEnabled(not active)
        self.left.combo.setEnabled(not active)
        self._configure_timer()
        self._show_scramble()
        self._refresh_mode_bar()
        self._sync_mode_combo()
        self._update_status_line()
        self.central.setFocus()

    def _round_changed(self):
        self._show_scramble()
        self._refresh_mode_bar()

    def _round_attempt(self, raw_ms: int, penalty: int):
        """Tempo di un tentativo: si conferma come con il giudice (a timer fermo)."""
        self.timer.reset()
        QTimer.singleShot(0, lambda: self._confirm_attempt(raw_ms, penalty))

    def _confirm_attempt(self, raw_ms: int, penalty: int):
        from .competition import AttemptDialog
        rnd = self.round
        if rnd is None:
            return
        dlg = AttemptDialog(self, rnd, rnd.make_attempt(raw_ms, penalty), self.settings["millis"],
                            self.settings["decimal_sep"])
        dlg.exec()
        if dlg.redo:
            rnd.redo_with_extra()
            self.show_toast(f"Rifai il tentativo con lo scramble di riserva {rnd.current_label()}", 3500)
        else:
            rnd.confirm(dlg.attempt)
        if rnd.finished:
            self._finish_round()
        self.central.setFocus()

    def _finish_round(self):
        from .competition import RoundResultDialog
        rnd, challenge = self.round.to_round(), self.round.challenge
        self.comp_store.add_round(rnd)
        if challenge:
            self.comp_store.challenges[challenge["id"]] = challenge
        try:
            self.comp_store.save()
        except OSError as e:
            self.show_toast(f"Errore di salvataggio: {e}", 5000)
        self.round = None
        self._set_round_ui(False)
        RoundResultDialog(self, rnd, self.comp_store, self.settings["decimal_sep"]).exec()
        self.central.setFocus()

    def abandon_round(self) -> bool:
        if self.round is None:
            return True
        what = "la sfida" if self.round.challenge else "la gara"
        if self.round.attempts and not self._confirm("Abbandona", f"Abbandonare {what}? I tentativi fatti non "
                                                                  "vengono salvati.", "Abbandona"):
            return False
        self.round = None
        self._set_round_ui(False)
        return True

    def open_challenge(self):
        """Crea una sfida (codice da condividere) o partecipa con un codice."""
        from .competition import ChallengeCodeDialog, ChallengeDialog
        event = self.store.current.event
        dlg = ChallengeDialog(self, event, self.personal.data.get("name", ""))
        if not dlg.exec() or dlg.choice is None:
            self._sync_mode_combo()
            self.central.setFocus()
            return
        what, data = dlg.choice
        if what == "join":
            self.start_competition(data)
            return
        n = ATTEMPTS[get_event(event).comp_format]
        scr = self._reserve_scrambles(event, n + EXTRAS)
        if scr is None:
            self._sync_mode_combo()
            self.central.setFocus()
            return
        challenge = new_challenge(event, data, scr[:n], scr[n:])
        ChallengeCodeDialog(self, challenge_code(challenge)).exec()
        self.start_competition(challenge)

    def open_history(self):
        from .competition import HistoryDialog
        HistoryDialog(self, self.comp_store, self.settings["decimal_sep"]).exec()
        self.central.setFocus()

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
        if self.timer.state in TIMING_STATES or self.round is not None:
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
        if self.timer.state in TIMING_STATES or self.round is not None:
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

