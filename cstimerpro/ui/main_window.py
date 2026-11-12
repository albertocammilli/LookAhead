"""Finestra principale."""

from __future__ import annotations

from cstimerpro.i18n import tr

import math
import os
import sys
import time
from concurrent.futures import ThreadPoolExecutor

import numpy as np

from PyQt6.QtCore import QByteArray, QEvent, QProcess, QSize, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QColor, QFont, QGuiApplication, QIcon, QPixmap
from PyQt6.QtWidgets import (QAbstractSpinBox, QApplication, QDialog, QFormLayout, QHBoxLayout, QLabel,
                             QLineEdit, QMainWindow, QMenu, QPlainTextEdit, QPushButton, QScrollArea, QSplitter,
                             QStackedWidget, QTextEdit, QToolButton, QVBoxLayout, QWidget)

from .. import APP_NAME
from ..cases import CASES, SET_NAMES, case_channel
from ..competition import ATTEMPTS, EXTRAS, CompetitionStore, format_result
from ..events import EVENT_ORDER, EVENTS, get_event
from ..model import KIND_NORMAL, KIND_TRAINING, Solve, default_name_number, session_name
from ..paths import cache_dir, scramble_file
from ..progress import goal_progress, record_hits
from ..puzzles.models import RECON_KINDS
from ..recon import analyze as analyze_recon
from ..stats import best_values, kind_size, trim_count
from ..timefmt import (PEN_DNF, PEN_OK, PEN_PLUS2, format_ms, format_solve, format_value, parse_manual,
                       set_pct_decimals, truncate)
from ..undo import DeletedSolve, UndoStack
from . import motion
from .audio_input import STACKMAT_STATUS_COLORS, StackmatInput
from .background import BACKGROUND_KEYS, Central
from .charts import ChartTheme
from .icons import app_icon, event_icon, logo_pixmap, ui_icon
from .modes import MODE_COMP, MODE_NORMAL, MODE_TIPS, MODE_TRAINING, ModeBar
from .notices import RecordBanner, Toast
from .personal import Dashboard, PersonalData
from .event_selector import EventSelector
from .responsive import (COMPACT_BELOW, CenterColumn, ContentScroll, SideTabs, hidden_on_purpose, plan_side,
                         side_widths)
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
METHODS = [("space", "Timer", "keyboard"), ("manual", tr('Manuale'), "manual")]
GLOW_KEYS = {"timer_hold", "timer_ready", "timer_inspect", "timer_inspect_late"}
NO_CUBE_STATES = {RUNNING, INSPECT, INSPECT_HOLD, INSPECT_READY}
# rotazione del cubo in pausa mentre si tiene premuta la barra: nulla deve mettersi
# in mezzo tra il rilascio e la partenza del timer
NO_SPIN_STATES = {HOLD, READY, INSPECT_PENDING}
# stati in cui la tastiera appartiene al timer (anche la ripetizione automatica dei tasti)
KEY_STATES = TIMING_STATES | {STOPPED, HOLD, READY, INSPECT_PENDING}
INSPECTION_STATES = {INSPECT, INSPECT_HOLD, INSPECT_READY}
# dalla pressione della barra alla fine della solve: nessuna animazione (motion.set_busy)
MOTION_BUSY_STATES = TIMING_STATES | {HOLD, READY, INSPECT_PENDING}

# impostazioni che entrano nel foglio di stile o nel font dell'app (QSS rigenerato da capo)
STYLE_KEYS = {"theme", "colors", "panel_opacity", "corner_radius", "ui_font_family", "ui_font_size"}
STACKMAT_KEYS = {"input_method", "stackmat_auto", "stackmat_device", "stackmat_protocol", "stackmat_use_header",
                 "stackmat_channel"}
# impostazioni che il timer legge (configure): le altre non lo toccano
TIMER_KEYS = {"hold_time", "stop_key", "timer_update", "inspection", "millis", "decimal_sep", *STACKMAT_KEYS}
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
    "notify_kinds", "notify_rank_kinds", "notify_ever", "notify_day", "notify_week", "notify_month", "notification_seconds",
    "large_view_mode", "training_pick", "training_top", "training_front", "language",
    "animations", "animation_speed", "startup_animation", "focus_mode", "onboarding_done",
}
MODE_ICONS = {MODE_TRAINING: "target", MODE_COMP: "flag"}
READY_FLAG = "--ready-file="       # la nuova istanza crea questo file al primo disegno
HANDOVER_TIMEOUT = 40.0             # s: oltre, la nuova istanza è viva ma lenta e ci si fida
PENALTY_ORDER = {PEN_OK: 0, PEN_PLUS2: 1, PEN_DNF: 2}


def process_alive(pid: int) -> bool:
    """True finché il processo con quel pid esiste ancora."""
    if sys.platform != "win32":
        try:
            os.kill(pid, 0)
        except OSError:
            return False
        return True
    import ctypes
    from ctypes import wintypes
    k32 = ctypes.windll.kernel32
    k32.OpenProcess.restype = wintypes.HANDLE
    k32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    k32.GetExitCodeProcess.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
    k32.CloseHandle.argtypes = [wintypes.HANDLE]
    handle = k32.OpenProcess(0x1000, False, pid)         # PROCESS_QUERY_LIMITED_INFORMATION
    if not handle:
        return False
    code = wintypes.DWORD()
    ok = k32.GetExitCodeProcess(handle, ctypes.byref(code))
    k32.CloseHandle(handle)
    return bool(ok) and code.value == 259                # STILL_ACTIVE


def start_detached(args: list[str]) -> tuple[bool, int]:
    """Avvia una nuova istanza dell'app staccata da questa (QProcess.startDetached).
    Nell'eseguibile a file unico (PyInstaller) la nuova istanza deve estrarsi da sola: altrimenti
    riuserebbe la cartella temporanea di questa, che sparisce quando questa si chiude."""
    reset = getattr(sys, "frozen", False)
    if reset:
        os.environ["PYINSTALLER_RESET_ENVIRONMENT"] = "1"
    try:
        return QProcess.startDetached(sys.executable, args)
    finally:
        if reset:
            os.environ.pop("PYINSTALLER_RESET_ENVIRONMENT", None)


class DetachedProcess:
    """Processo avviato staccato: `poll` come in subprocess (None finché è vivo)."""

    def __init__(self, pid: int):
        self.pid = pid

    def poll(self):
        return None if process_alive(self.pid) else 1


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
        self.round = None                          # turno in corso
        self._competition_mode = False
        self._competition_event = "333"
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
        self.stackmat_status = ("off", tr('Stackmat non attivo'))      # (codice, testo)
        self._stackmat_live = False             # arriva il segnale di uno Stackmat
        self._stackmat_announced = False        # ultimo cambio Stackmat / barra già avvisato
        self._celebration_kinds: list[str] = []
        self._timer_config_pending = False      # impostazioni del timer cambiate durante la solve
        self._session_tops: dict = {}           # (sessione, tipo) -> (serie, n, migliori valori)
        self._tops_cache: dict = {}             # tipo -> (migliori di ogni sessione, classifica)
        self._embedded_view = None
        self._embedded_host = None
        self._view_normal_geometry = None
        self._view_initial_state = None
        # scala dell'interfaccia in uso: main.py la applica prima di creare la QApplication
        self.applied_scale = int(settings["ui_scale"])
        self._restart = False
        self._handed_over = False               # la nuova istanza è a schermo: niente più scritture
        self._frozen = False                    # salvato tutto per il passaggio di consegne
        self._handover = None                   # (processo figlio, file di pronto, finestrella, timer, scadenza)
        self.ready_file = ""                    # avviata da un'istanza precedente: file da creare al primo disegno
        self.offer_onboarding = False           # main.py: benvenuto del primo avvio (mai nei test)

        motion.install(QApplication.instance())   # stato dei pulsanti e dialoghi che sfumano
        self._revealed = False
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
        self.save_error.connect(lambda msg: self.show_toast(tr('Errore di salvataggio: {0}', f'{msg}'), 5000))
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
        self.left.can_interact = self._ui_free       # niente menu durante la solve
        self.btn_profile = QToolButton()
        self.btn_profile.setToolTip(tr('Profilo: riepilogo, record, andamento, confronti tra periodi, attività (Ctrl+P; Ctrl+D apre il riepilogo)'))
        self.btn_settings = QToolButton()
        self.btn_settings.setToolTip(tr('Impostazioni (Ctrl+,)'))
        for b in (self.btn_profile, self.btn_settings):
            b.setProperty("ghost", True)
            b.setIconSize(QSize(18, 18))
            b.setFixedSize(34, 34)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
            self.left.header.addWidget(b)
        self.event_combo = EventSelector()
        self.event_combo.can_open = self._ui_free
        self.event_combo.setIconSize(QSize(22, 22))
        self.event_combo.setToolTip(tr('Evento'))
        for eid in EVENT_ORDER:
            self.event_combo.addItem(EVENTS[eid].name, eid)
        cap = self.event_caption = QLabel(tr('EVENTO'))
        cap.setProperty("heading", True)
        self.left.controls.insertWidget(0, cap)
        self.left.controls.insertWidget(1, self.event_combo)
        mrow = QHBoxLayout()
        mrow.setSpacing(8)
        self.method_seg = Segmented(METHODS)
        for i, (mid, label, _) in enumerate(METHODS):
            self.method_seg.buttons[mid].setToolTip(
                {"space": tr('Barra spaziatrice, o uno Stackmat collegato al microfono (rilevato da solo)'),
                 "manual": tr('Inserimento manuale')}[mid] + f"  (Alt+{i + 1})")
        mrow.addWidget(self.method_seg, 1)
        self.sm_dot = QLabel()
        self.sm_dot.setFixedSize(10, 10)
        self.sm_dot.setToolTip(tr('Stato Stackmat'))
        mrow.addWidget(self.sm_dot)
        self.left.controls.addLayout(mrow)
        modes_row = QHBoxLayout()
        self.btn_competition = QPushButton(tr('Gara'))
        self.btn_training = QPushButton("Algorithm trainer")
        for button, mode in ((self.btn_competition, MODE_COMP), (self.btn_training, MODE_TRAINING)):
            button.setCheckable(True)
            button.setToolTip(MODE_TIPS[mode])
            button.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            button.clicked.connect(lambda _checked, m=mode: self.change_mode(MODE_NORMAL if self.current_mode() == m else m))
            modes_row.addWidget(button)
        self.left.controls.addLayout(modes_row)
        self.left_scroll = QScrollArea()
        self.left_scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        self.left_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.left_scroll.setWidgetResizable(True)
        self.left_scroll.setMinimumWidth(260)
        self.left_scroll.setWidget(self.left)
        self.splitter.addWidget(self.left_scroll)
        # statistiche, lista, grafico piccolo: blocchi che _arrange_side sistema qui sotto ai
        # controlli, nella colonna destra o nelle schede, secondo lo spazio
        left_lay = self.left.layout()
        for w in (self.left.stats_panel, self.left.case_panel, self.left.list_panel, self.left.chart_panel):
            left_lay.removeWidget(w)
        self.left_body = QVBoxLayout()
        self.left_body.setSpacing(12)
        left_lay.insertLayout(2, self.left_body, 1)

        # --- colonna centrale: scramble, cubo + tempo, medie
        center = self.center_column = CenterColumn()
        cl = center.lay
        self.mode_bar = ModeBar()
        cl.addWidget(self.mode_bar)
        self.scramble_bar = QWidget()
        sb = QHBoxLayout(self.scramble_bar)
        sb.setContentsMargins(0, 0, 0, 0)
        sb.setSpacing(4)
        self.btn_last = QToolButton()
        self.btn_last.setToolTip(tr('Scramble precedente (Ctrl+←)'))
        self.btn_reroll = QToolButton()
        self.btn_reroll.setToolTip(tr('Nuovo scramble (Ctrl+→)'))
        # modalità concentrazione: solo scramble e tempo (anche da fermo); il pulsante resta
        # qui, nella colonna centrale, così si esce anche con le colonne nascoste
        self.btn_focus = QToolButton()
        self.btn_focus.setCheckable(True)
        self.btn_focus.setToolTip(tr('Modalità concentrazione: solo scramble e tempo (F)'))
        for b in (self.btn_focus, self.btn_last, self.btn_reroll):
            b.setProperty("ghost", True)
            b.setIconSize(QSize(18, 18))
            b.setFixedSize(36, 36)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
        policy = self.btn_focus.sizePolicy()
        policy.setRetainSizeWhenHidden(True)        # nascosto in gara: lo scramble resta centrato
        self.btn_focus.setSizePolicy(policy)
        # DNF senza tempo: con lo Stackmat, se il timer non parte, non c'è un tempo a cui darlo
        self.btn_dnf = QToolButton()
        self.btn_dnf.setText("DNF")
        self.btn_dnf.setToolTip(tr('Registra un DNF senza tempo su questo scramble (per esempio se il timer non è partito)'))
        self.btn_dnf.setFixedSize(52, 30)           # con il bordo, come il DNF del dettaglio: è un'azione
        self.btn_dnf.setCursor(Qt.CursorShape.PointingHandCursor)
        left_side = QWidget()
        left_side.setFixedWidth(116)                # quanto i tre pulsanti a destra: scramble centrato
        ls = QHBoxLayout(left_side)
        ls.setContentsMargins(0, 0, 0, 0)
        ls.addWidget(self.btn_dnf, 0, Qt.AlignmentFlag.AlignVCenter)
        ls.addStretch(1)
        sb.addWidget(left_side)
        self.scramble_text = ScrambleText()
        self.scramble_text.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        sb.addWidget(self.scramble_text, 1)
        sb.addWidget(self.btn_focus, 0, Qt.AlignmentFlag.AlignVCenter)
        sb.addWidget(self.btn_last, 0, Qt.AlignmentFlag.AlignVCenter)
        sb.addWidget(self.btn_reroll, 0, Qt.AlignmentFlag.AlignVCenter)
        cl.addWidget(self.scramble_bar)

        # cubo + tempo
        self.timer_display = TimerDisplay()          # con l'alone disegnato da sé (set_glow)
        self.preview = PuzzleView()
        self.preview_toggle = Segmented([("2d", "2D", None), ("3d", "3D", None)], compact=True)
        self.preview_toggle.buttons["2d"].setToolTip(tr('Net 2D con tutte le facce'))
        self.preview_toggle.buttons["3d"].setToolTip(tr('Vista 3D: trascina per ruotare, doppio clic per reimpostare'))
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
        self.competition_home = QWidget()
        home_layout = QVBoxLayout(self.competition_home)
        home_layout.addStretch(1)
        title = QLabel(tr('La tua prossima gara'))
        title.setAlignment(Qt.AlignmentFlag.AlignCenter)
        title.setStyleSheet("font-size: 24pt; font-weight: 600;")
        home_layout.addWidget(title)
        hint = QLabel(tr('Scegli l’evento e prepara il turno.\nTentativi e risultati saranno conservati nello storico gare.'))
        hint.setWordWrap(True)
        hint.setAlignment(Qt.AlignmentFlag.AlignCenter)
        hint.setProperty("hint", True)
        home_layout.addWidget(hint)
        self.btn_new_competition = QPushButton(tr('Nuova gara…'))
        self.btn_new_competition.setProperty("primary", True)
        self.btn_new_competition.clicked.connect(self.start_competition)
        home_layout.addWidget(self.btn_new_competition, 0, Qt.AlignmentFlag.AlignHCenter)
        home_layout.addStretch(1)
        self.competition_home.hide()
        cl.addWidget(self.competition_home, 1)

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
            c.setToolTip(tr('Clic: i tempi che compongono la ao{0} attuale', f'{n}'))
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
        self.detail_scroll = ContentScroll()       # alto quanto il dettaglio, sopra alle schede
        self.detail_scroll.setWidget(inner)
        self.detail_scroll.setWidgetResizable(True)
        self.detail_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.detail_scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        self.detail.frame.installEventFilter(self)   # cambia altezza: si ricontrolla la disposizione
        self._arrange_pending = False
        self.dashboard = Dashboard(self)
        self.right = QWidget()
        self.right.setMinimumWidth(290)
        # niente area a scorrimento qui: con i testi che vanno a capo darebbe ai blocchi la loro
        # altezza ideale invece di quella disponibile ("Il tuo spazio" finirebbe sotto il bordo)
        self.right_body = QVBoxLayout(self.right)
        self.right_body.setContentsMargins(0, 0, 0, 0)
        self.right_body.setSpacing(12)              # come la colonna sinistra
        self.splitter.addWidget(self.right)
        self.splitter.setStretchFactor(0, 0)
        self.splitter.setStretchFactor(1, 1)
        self.splitter.setStretchFactor(2, 0)
        self.splitter.splitterMoved.connect(self._side_dragged)

        # blocchi delle colonne laterali (vedi responsive.plan_side)
        self.left.list_panel.side_stretch = True
        self.detail_scroll.side_stretch = True
        self.side_tabs = SideTabs({"times": tr('Tempi'), "stats": tr('Statistiche'), "detail": "Solve",
                                   "space": tr('Il tuo spazio')})
        self.side_tabs.side_stretch = True
        self._side_blocks = {"stats": [self.left.stats_panel, self.left.case_panel],
                             "times": [self.left.list_panel], "chart": [self.left.chart_panel],
                             "detail": [self.detail_scroll], "space": [self.dashboard]}
        self._parking = QWidget(self.central)       # blocchi tra una disposizione e l'altra
        self._parking.hide()
        self._side_plan = None
        self._left_width = 260                      # colonna sinistra (px, la sceglie l'utente)
        self._right_ratio = 0.19                    # colonna destra / larghezza della finestra
        self._arranging = False
        self.left.case_table.toggle.toggled.connect(lambda _on: QTimer.singleShot(0, self._arrange_side))

        # messaggi temporanei e riquadro dei record
        self.toast = Toast(self.central, self._place_toast)
        self.record_banner = RecordBanner(self.central, self._place_celebration)
        self.record_banner.clicked.connect(self._celebration_menu)

        for w in (self.btn_settings, self.btn_profile, self.event_combo, self.btn_last,
                  self.btn_reroll, self.btn_dnf):
            w.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self._chart_session = None                  # sessione mostrata nel grafico piccolo

    def _connect(self):
        self.btn_settings.clicked.connect(lambda: self.open_settings())
        self.btn_profile.clicked.connect(lambda: self.open_profile("records"))
        self.event_combo.activated.connect(lambda i: self.change_event(self.event_combo.itemData(i)))
        self.chip_ao5.clicked.connect(lambda: self._chip_clicked(5))
        self.chip_ao12.clicked.connect(lambda: self._chip_clicked(12))
        self.method_seg.changed.connect(self._method_clicked)
        self.btn_last.clicked.connect(self.previous_scramble)
        self.btn_focus.clicked.connect(lambda _on: self.toggle_focus())
        self.btn_reroll.clicked.connect(self.reroll)
        self.btn_dnf.clicked.connect(lambda: self.add_dnf())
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
        cp.chart.solve_clicked.connect(lambda _key, i: (self.show_detail(i), self._reveal_detail()))
        self.left.table.clicked.connect(lambda _index: self._reveal_detail())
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
        self.timer.stackmat_lost.connect(self._on_stackmat_lost)
        self.timer.stackmat_rejected.connect(self._on_stackmat_rejected)

        self.scrambles.changed.connect(self._on_scramble_changed)
        self.scrambles.status.connect(self._on_scramble_status)
        self.scrambles.error.connect(lambda msg: self.show_toast(tr('Errore nel generatore di scramble'), 5000)
                                     or print(msg))
        self.stackmat.state.connect(self._on_stackmat_state)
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
        if changed("animations", "animation_speed", *STYLE_KEYS):
            s = self.settings
            motion.configure(s["animations"], int(s["animation_speed"]), s["colors"], int(s["corner_radius"]))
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
        if not all_keys and not keys.isdisjoint({"training_top", "training_front"}):
            self._refresh_scramble()
            self._refresh_mode_bar()
        if not all_keys and "millis" in keys:
            self._load_session(select_last=False)
        elif refresh and (all_keys or not keys <= QUIET_KEYS):
            self._refresh_views()
        self._update_status_line()
        self.stage.relayout()
        self.btn_focus.setChecked(bool(self.settings["focus_mode"]))
        self.scramble_text.setToolTip(self._scramble_tip())
        self._apply_context_visibility()

    def _apply_colors(self):
        """Icone e colori che dipendono dal tema o dai colori dei puzzle."""
        c = self.settings["colors"]
        muted = c["text_muted"]
        self.btn_settings.setIcon(ui_icon("gear", muted))
        self.btn_profile.setIcon(ui_icon("user", muted))
        self.left.chart_panel.set_theme(ChartTheme(c), muted)
        self.btn_last.setIcon(ui_icon("back", muted))
        focus_icon = QIcon()
        focus_icon.addPixmap(ui_icon("focus", muted).pixmap(36, 36), QIcon.Mode.Normal, QIcon.State.Off)
        focus_icon.addPixmap(ui_icon("focus", c["accent"]).pixmap(36, 36), QIcon.Mode.Normal, QIcon.State.On)
        self.btn_focus.setIcon(focus_icon)
        self.btn_reroll.setIcon(ui_icon("reroll", muted))
        self.method_seg.set_icon_colors(muted, accent_text_color(c))
        self.left.set_icons(muted)
        self.left.brand_icon.setPixmap(self._brand_pixmap())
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
        if changed(*TIMER_KEYS):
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
        """Colori del puzzle: nell'Algorithm trainer con il giallo sopra, se lo scramble si
        applica così."""
        if self.store.current.kind == KIND_TRAINING and not self._competition_mode:
            return training_face_colors(self.settings)
        if self.current_event().id == "333lsls":
            return [self.settings.puzzle_color(f"cube_{f}") for f in "DLFURB"]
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
        # il cambio avviene solo a timer fermo: una solve in corso finisce con il metodo con cui è
        # partita (e durante lo Stackmat il segnale può sparire per qualche istante e tornare)
        if self.timer.state == IDLE:
            self._configure_timer()
            self._announce_stackmat()

    def _announce_stackmat(self):
        """Avviso del passaggio tra Stackmat e barra spaziatrice, solo a timer fermo e solo se
        lo stato è diverso dall'ultimo avvisato: un segnale perso e tornato durante la solve
        non fa comparire nulla."""
        if self._stackmat_announced == self._stackmat_live:
            return
        self._stackmat_announced = self._stackmat_live
        self.show_toast(tr('Stackmat collegato: i tempi arrivano dal timer') if self._stackmat_live
                        else tr('Stackmat scollegato: di nuovo la barra spaziatrice'))

    def _configure_timer(self):
        """Metodo e regole del timer. A timer in uso si rimanda al ritorno a riposo
        (`_on_timer_state`): configurare ora annullerebbe la preparazione o l'ispezione."""
        s = self.settings
        if self.timer.state == IDLE:
            self._timer_config_pending = False
            ev = self.current_event()
            # In gara l'ispezione è obbligatoria, tranne che per il blindfolded.
            inspection = not ev.blind and (self.round is not None or bool(s["inspection"]))
            self.timer.configure(self.effective_method(), s["hold_time"], s["stop_key"], s["timer_update"],
                                 s["millis"], inspection, s["decimal_sep"])
        else:
            self._timer_config_pending = True
        # segnaposto corto come un tempo: "tempo" non ci stava nella casella stretta
        self.manual_input.setPlaceholderText(format_ms(0, s["millis"], s["decimal_sep"]))
        self.manual_input.setToolTip(tr("Invio per registrare · 1234 = 12.34 · '+' finale = +2 già compreso · 'dnf' = DNF"))

    def _save_settings(self):
        if self._frozen:                    # passaggio di consegne: scrive solo la nuova istanza
            return
        try:
            self.settings.save()
        except OSError:
            pass

    # ============================================================================== sessioni / eventi
    def current_event(self):
        return get_event(self._competition_event if self._competition_mode else self.store.current.event)

    def _load_session(self, select_last=True):
        s = self.store.current
        s.ensure_stats(self.settings["millis"])         # ricalcolo solo se non sono aggiornate
        self.left.model.attach(s)                       # i calcoli della lista in _refresh_views
        self._manual_insp = None                        # ispezione fatta per un'altra sessione
        idx = self.event_combo.findData(self.current_event().id)
        if idx >= 0:
            self.event_combo.setCurrentIndex(idx)
        self._apply_puzzle_colors()
        self._configure_timer()
        self._refresh_scramble()
        if select_last or self.detail_index is None or self.detail_index >= len(s.solves):
            self.detail_index = len(s.solves) - 1 if s.solves else None
        self._refresh_views()
        self._update_status_line()

    # -- modalità: tipo della sessione aperta, oppure pagina Gara ---------------------
    def current_mode(self) -> str:
        if self._competition_mode:
            return MODE_COMP
        return MODE_TRAINING if self.store.current.kind == KIND_TRAINING else MODE_NORMAL

    def current_case(self) -> str | None:
        s = self.store.current
        if s.kind != KIND_TRAINING or self._competition_mode:
            return None
        return self.case_queue.case_for(s, self.settings["training_pick"])

    def current_channel(self) -> str | None:
        """Da dove arrivano gli scramble: l'evento o il caso dell'allenamento (None in gara)."""
        if self._competition_mode:
            return None
        if self.store.current.kind == KIND_TRAINING:
            case = self.current_case()
            return case_channel(case, self.settings["training_top"], self.settings["training_front"]) if case else None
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
        if s.kind == KIND_TRAINING and not self._competition_mode:
            for case in self.case_queue.upcoming(s, self.settings["training_pick"]):
                self.scrambles.prefetch(case_channel(case, self.settings["training_top"], self.settings["training_front"]))
        self._show_scramble()

    def _show_scramble(self):
        scr = self.current_scramble()
        if scr:
            self.scramble_text.set_text(scr)
            self.preview.set_scramble(scr)
        else:
            s = self.store.current
            if self._competition_mode:
                text = tr('Scegli l’evento e avvia una nuova gara')
            elif s.kind == KIND_TRAINING and not s.training.get("cases"):
                text = tr('Scegli i casi da allenare')
            else:
                text = self._scramble_wait_text or tr('Generazione scramble...')
            self.scramble_text.set_text(text, placeholder=True)
            self.preview.set_scramble(None)
        ch = self.current_channel()
        self.btn_last.setEnabled(bool(ch) and self.store.current.kind != KIND_TRAINING
                                 and self.scrambles.has_previous(ch))
        self.btn_reroll.setEnabled(not self._competition_mode)
        self.btn_dnf.setEnabled(bool(scr))

    def _sync_mode_buttons(self):
        self.btn_competition.setChecked(self.current_mode() == MODE_COMP)
        self.btn_training.setChecked(self.current_mode() == MODE_TRAINING)
        self.event_combo.wca_only = self._competition_mode

    def change_mode(self, mode: str):
        if not self._ui_free() or mode == self.current_mode():
            self._sync_mode_buttons()
            return
        if self.round is not None and not self.abandon_round():
            self._sync_mode_buttons()
            return
        # Timer, Gara e Algorithm trainer si scambiano con una transizione, non a scatti
        motion.morph(self.central, lambda: self._switch_mode(mode), self._columns)

    def _switch_mode(self, mode: str):
        if mode == MODE_COMP:
            self._competition_mode = True
            event = self.store.current.event
            self._competition_event = event if get_event(event).wca else "333"
            self.timer.reset()
            self._set_round_ui(False)
        else:
            self._competition_mode = False
            event = self.store.current.event
            if mode == MODE_TRAINING:
                if not get_event(event).training:
                    event = "333"
                if not self._open_session(event, KIND_TRAINING):
                    self._load_session()
            elif self.store.current.kind != KIND_NORMAL:
                self._open_session(event, KIND_NORMAL)
            else:
                self._load_session()
        self._sync_mode_buttons()

    def leave_mode(self):
        self.change_mode(MODE_NORMAL)

    def _apply_context_visibility(self):
        comp = self._competition_mode
        training = self.current_mode() == MODE_TRAINING
        self.event_combo.training_only = training
        hidden = self.timer.state in TIMING_STATES and self.settings["hide_while_timing"]
        focus = self.focus_on()
        self.left_scroll.setVisible(not hidden and not focus)
        compact = self._side_plan is not None and self._side_plan.compact
        self.event_caption.setVisible(not compact)
        self.left.session_caption.setVisible(not comp and not compact)
        self.left.combo.setVisible(not comp)
        self.left.btn_menu.setVisible(not comp)
        self.left.stats_panel.setVisible(not comp and not training)
        self.left.list_panel.setVisible(not comp)
        self.left.case_panel.setVisible(training)
        self.left.chart_panel.setVisible(not comp and not training and bool(self.settings["chart_show"]))
        self.left.competition_panel.setVisible(comp)
        self.left.competition_spacer.setVisible(comp)
        self.left.table.setColumnHidden(2, training)
        self.left.table.setColumnHidden(3, training)
        self.side_tabs.set_label("stats", tr('Casi') if training else tr('Statistiche'))
        self._arrange_side()
        self.chips.setVisible(not comp and not training and not hidden and not focus)
        self.stage.setVisible(not comp or self.round is not None)
        landing = comp and self.round is None
        self.competition_home.setVisible(landing)
        self.scramble_bar.setVisible(not landing and not hidden)
        for widget, retain in ((self.scramble_bar, not landing), (self.chips, not comp and not training)):
            policy = widget.sizePolicy()
            policy.setRetainSizeWhenHidden(retain)
            widget.setSizePolicy(policy)
        self.btn_profile.setVisible(not comp)
        self.btn_focus.setVisible(not comp)         # la gara ha la sua disposizione
        if comp:
            text = tr('{0} gare nello storico', f'{len(self.comp_store.rounds)}')
            if self.round is not None:
                rnd = self.round
                text = tr('{0} · {1}\n\nTentativi confermati: {2}/{3}', f'{rnd.name}', f'{rnd.round_name}', f'{len(rnd.attempts)}', f'{rnd.total}')
                text += "".join(f"\n{i + 1}.  {format_result(a.value, self.settings['decimal_sep'])}" for i, a in enumerate(rnd.attempts))
            self.left.competition_info.setText(text)

    # -- colonne laterali adattive (responsive.plan_side) ---------------------------------
    def _side_heights(self, compact: bool = False) -> dict:
        left = self.left
        top = left.controls.parentWidget()
        gap = left.layout().spacing()
        caps = (self.event_caption, left.session_caption)
        cap_h = [c.sizeHint().height() + left.controls.spacing() for c in caps]
        # le didascalie nascoste ora (compatto) si rimettono nel conto dell'intestazione
        head = (left.header.sizeHint().height() + top.sizeHint().height() + 2 * gap
                + sum(h for c, h in zip(caps, cap_h) if hidden_on_purpose(c)))
        stats = next((w.sizeHint().height() for w in self._side_blocks["stats"] if not hidden_on_purpose(w)), 0)
        chart = left.chart_panel
        detail = self.detail
        need = detail.frame.sizeHint().height()
        # quello che dipende dalla singola solve non conta: le misure della ricostruzione e
        # le righe in più di commento e ricostruzione (crescono mentre si scrive)
        if not hidden_on_purpose(detail.recon_info):
            need -= detail.recon_info.sizeHint().height() + 6
        for box in (detail.comment_box, detail.recon_box):
            if not hidden_on_purpose(box):
                need -= max(0, box.height() - (box.fontMetrics().lineSpacing() + 14))
        return dict(head=head, captions=sum(cap_h), stats=stats,
                    chart=0 if hidden_on_purpose(chart) else chart.sizeHint().height(),
                    times=max(223 if compact else 250, left.list_panel.minimumSizeHint().height()),
                    detail=need + 8, space=340, tabbar=40, gap=gap)

    def _arrange_side(self):
        """Dispone statistiche, lista, grafico piccolo, dettaglio e "Il tuo spazio" secondo lo
        spazio della finestra: tre colonne, blocchi spostati a destra o schede."""
        if self._arranging:
            return
        W, H = self.splitter.width(), self.splitter.height()
        if W < 100 or H < 100:
            return
        # finestra bassa: grafico piccolo e lista un po' più bassi, poi si misura
        compact = H < COMPACT_BELOW
        self.left.chart_panel.set_compact(compact)
        self.left.set_compact(compact)
        plan = plan_side(W, H, self._side_heights(compact))
        if plan != self._side_plan:
            self._apply_side_plan(plan)
            # le didascalie EVENTO e SESSIONE seguono il piano: nascoste solo in compatto
            self.event_caption.setVisible(not plan.compact)
            self.left.session_caption.setVisible(not self._competition_mode and not plan.compact)
        # colonna destra: solo con tre colonne, fuori dalla gara e se la solve non la nasconde
        hidden = self.timer.state in TIMING_STATES and self.settings["hide_while_timing"]
        self.right.setVisible(not self._competition_mode and not hidden and plan.columns == 3
                              and not self.focus_on())
        self._apply_side_widths()
        self.side_tabs.sync()
        if self._competition_mode:              # in gara niente dettaglio né il tuo spazio
            self.side_tabs.hide()

    def _deferred_arrange(self):
        self._arrange_pending = False
        self._arrange_side()

    def _apply_side_plan(self, plan):
        self._arranging = True
        blocks = self._side_blocks
        widgets = [w for ws in blocks.values() for w in ws]
        hidden = {w: hidden_on_purpose(w) for w in widgets}
        # tutti al parcheggio: le pagine delle schede vecchie si buttano senza di loro
        for w in widgets + [self.side_tabs]:
            w.setParent(self._parking)
        self.side_tabs.set_pages([])
        for body in (self.left_body, self.right_body):
            while body.count():
                body.takeAt(0)
        tabbed = set()
        single = False                          # una scheda sola: niente pillola, resta il titolo
        for column, body in ((plan.left, self.left_body), (plan.right, self.right_body)):
            has_tabs = any(isinstance(item, tuple) for item in column)
            for item in column:
                if isinstance(item, tuple):
                    pages = [(key, [w for b in names for w in blocks[b]]) for key, names in item[1]]
                    tabbed = {b for _key, names in item[1] for b in names}
                    single = len(pages) == 1
                    body.addWidget(self.side_tabs, 1)
                    self.side_tabs.set_pages(pages)
                else:
                    for w in blocks[item]:
                        # il dettaglio si allunga solo senza schede sotto: con le schede tiene
                        # la sua altezza e lo spazio che avanza va a loro
                        stretch = getattr(w, "side_stretch", False) and not (item == "detail" and has_tabs)
                        body.addWidget(w, 1 if stretch else 0)
        for w, was_hidden in hidden.items():
            w.setVisible(not was_hidden)
        self.side_tabs.show()
        # nelle schede il titolo della scheda sostituisce quello del riquadro
        self.left.stats_heading.setVisible("stats" not in tabbed or single)
        self.left.case_panel.heading.setVisible("stats" not in tabbed or single)
        self.left.list_heading.setVisible("times" not in tabbed or single)
        self.dashboard.title.setVisible("space" not in tabbed or single)
        if "space" in tabbed:
            # in una scheda riempie la pagina, ma senza riquadri sproporzionati
            self.dashboard.setMinimumHeight(300)
            self.dashboard.setMaximumHeight(400)
        else:
            self.dashboard.setFixedHeight(340)
        self._side_plan = plan
        self._arranging = False

    def _apply_side_widths(self):
        plan = self._side_plan
        W = self.splitter.width()
        left, right = side_widths(plan.columns, W, self._left_width, self._right_ratio)
        handles = self.splitter.handleWidth() * (2 if plan.columns == 3 else 1)
        center = max(200, W - left - right - handles)
        sizes = [left, center, right] if plan.columns == 3 else [left, center, 0]
        current = self.splitter.sizes()
        if len(current) != 3 or any(abs(a - b) > 2 for a, b in zip(current, sizes) if b):
            self.splitter.setSizes(sizes)

    def _side_dragged(self, _pos, _index):
        """Divisori trascinati: la colonna sinistra resta larga così, la destra mantiene la
        proporzione anche ridimensionando la finestra."""
        sizes, W = self.splitter.sizes(), max(1, self.splitter.width())
        if sizes[0]:
            self._left_width = sizes[0]
        if self._side_plan is not None and self._side_plan.columns == 3 and sizes[2]:
            self._right_ratio = sizes[2] / W

    def _reveal_detail(self):
        """Solve scelta con un clic: se il dettaglio sta in una scheda, la si apre."""
        if self.side_tabs.has("detail"):
            self.side_tabs.select("detail")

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
            else:
                target = self.store.new_session(event)
                self.show_toast(tr('Creata la sessione “{0}”', f'{target.name}'))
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
        if not self._ui_free():
            return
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

    def _refresh_mode_bar(self):
        mode = self.current_mode()
        s = self.store.current
        if mode == MODE_NORMAL:
            ev = self.current_event()
            if ev.hint:
                self.mode_bar.show_mode(event_icon(ev.id, self.settings.icon_colors()), f"<b>{ev.name}</b> · {ev.hint}", [])
            else:
                self.mode_bar.hide()
            return
        icon = ui_icon(MODE_ICONS[mode], self.settings.color("accent"))
        if mode == MODE_TRAINING:
            n = len(s.training.get("cases", []))
            from ..orientation import COLORS
            hold = (tr('{0} sopra, {1} davanti', f"{COLORS[self.settings['training_top']]}", f"{COLORS[self.settings['training_front']]}"))
            muted = self.settings.color("text_muted")
            # il set e i casi sono il dato; orientamento e ultimo caso il contesto, attenuato
            text = (f"<b>{SET_NAMES.get(s.training.get('set'), '')}</b> · {n} {(tr('caso') if n == 1 else tr('casi'))}"
                    f"<span style='color:{muted}'> · {hold}")
            last = s.solves[-1] if s.solves else None
            if last is not None and last.case in CASES and self.timer.state not in TIMING_STATES:
                time_text = format_solve(last.raw, last.penalty, self.settings["millis"], self.settings["decimal_sep"])
                text += tr(' · ultimo: <b>{0}</b> {1}', f'{CASES[last.case].name}', f'{time_text}')
            text += "</span>"
            self.mode_bar.show_mode(icon, text, [(tr('Scegli i casi…'), self.edit_cases), (tr('Torna al timer'), self.leave_mode)])
        elif self.round is not None:
            # scramble sbagliato: si cambia prima di partire, finché restano riserve
            left = self.round.extras_left()
            extra = [(tr('Scramble sbagliato (riserva {0})', f'{left}'), self.use_extra_scramble)] if left else []
            self.mode_bar.show_mode(icon, self.round.info_html(self.format_time),
                                    extra + [(tr('Abbandona turno'), self.abandon_round)])
        else:
            self.mode_bar.show_mode(icon, tr('<b>MODALITÀ GARA</b> · {0}', f'{self.current_event().name}'),
                                    [(tr('Torna al timer'), self.leave_mode)])

    def format_time(self, v: float) -> str:
        return format_value(v, self.settings["millis"], self.settings["decimal_sep"])

    def _rank_tops(self) -> dict:
        """Migliori valori (classifica dei PB) dove si confrontano le solve della sessione: la
        sessione stessa (con "solo i record della sessione") oppure tutte le
        sessioni normali dell'evento. Niente classifica nell'allenamento dei casi."""
        s = self.store.current
        if s.kind == KIND_TRAINING:
            self.left.model.rank_sessions = []
            return {}
        millis = self.settings["millis"]
        if self.settings["notify_session_only"]:
            scope = [s]
        else:
            scope = [x for x in self.store.sessions if x.event == s.event and x.is_normal]
        self.left.model.rank_sessions = scope
        n = int(self.settings["pb_rank_max"])
        tops = {}
        for k in ("single", "ao5", "ao12"):
            parts = [self._session_top(x, k, n, millis) for x in scope]
            old = self._tops_cache.get(k)
            if old is not None and len(old[0]) == len(parts) and all(a is b for a, b in zip(old[0], parts)):
                tops[k] = old[1]
                continue
            top = best_values(parts, n)
            if old is not None and np.array_equal(old[1], top):
                top = old[1]            # stessi valori: stesso oggetto, la lista non rifà le posizioni
            self._tops_cache[k] = (parts, top)
            tops[k] = top
        return tops

    def _session_top(self, session, kind: str, n: int, millis: bool):
        """Migliori `n` valori di una sessione, ricordati finché la sua serie non cambia: le
        statistiche non modificano mai un array sul posto (stesso oggetto, stessi valori).
        Dopo una solve si ricalcola solo la sessione aperta, non tutto l'evento."""
        st = session.ensure_stats(millis)
        series = st.series(kind)
        hit = self._session_tops.get((session.id, kind))
        if hit is not None and hit[0] is series and hit[1] == n:
            return hit[2]
        top = best_values([(series, st.dates)], n)
        self._session_tops[(session.id, kind)] = (series, n, top)
        return top

    def _refresh_views(self, *, refresh_dashboard=True, refresh_model=True):
        if refresh_dashboard:
            self.dashboard.refresh()
        s = self.store.current
        # Tutte le sessioni, salvo il filtro evento scelto nelle impostazioni.
        same = [x for x in self.store.sessions if not self.settings["sessions_filter_event"] or x.event == s.event]
        tops = self._rank_tops()
        if refresh_model:
            self.left.model.set_rank_tops(tops, compute=False)
            self.left.model.refresh()           # record, ricerca e posizioni in un colpo solo
        else:
            self.left.model.set_rank_tops(tops)
        self.left.set_sessions(same, self.store.current_id)
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        self.left.stats.update_stats(s.stats, millis, sep, QColor(self.settings.color("pb")),
                                     stat_kinds(self.settings["stats_averages"]))
        if self.settings["show_summary"]:
            mean = s.stats.mean()
            dnf = s.stats.count() - s.stats.count_ok()
            text = tr('media {0}', format_value(mean, millis, sep))
            self.left.summary.setText(text + (f"  ·  {dnf} DNF" if dnf else ""))
            self.left.summary.setToolTip(tr('{0} solve valide su {1}', f'{s.stats.count_ok()}', f'{s.stats.count()}'))
            self.left.summary.show()
        else:
            self.left.summary.hide()
        tc = self.settings.color("text")
        big = int(self.settings["ui_font_size"]) + 9
        for chip, n in ((self.chip_ao5, 5), (self.chip_ao12, 12)):
            chip.setText(f"ao{n}&nbsp;&nbsp;<span style='color:{tc}; font-weight:600; font-size:{big}pt'>"
                         f"{format_value(s.stats.avg_current(n), millis, sep)}</span>")
        self.left.case_panel.setVisible(s.kind == KIND_TRAINING)
        if s.kind == KIND_TRAINING:
            self.left.case_table.update_cases(s, millis, sep)
        self._refresh_mode_bar()
        self._sync_mode_buttons()
        self._refresh_chart()
        self._refresh_detail()
        self._refresh_idle_text()
        self._apply_context_visibility()

    def _refresh_chart(self):
        if not self.settings["chart_show"]:
            return
        s = self.store.current
        series = build_series(s, ["single"], 0, self.settings["millis"], with_lines=False)
        # le due medie sempre pronte (ao5, ao12): linee tenui nel grafico piccolo
        series.lines = {m: s.stats.series(m) for m in ("ao5", "ao12")}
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
            self.detail.set_recon(False, "", False)
            self.left.select_solve(None)
            return
        solve = s.solves[i]
        self.detail.show_solve(solve, i + 1, get_event(s.event).name, millis, sep,
                               is_last=(i == len(s.solves) - 1))
        # posizione attuale nella classifica dei PB (PB, PB2...) e caso dell'allenamento
        model = self.left.model
        tags = [f"{rank_label(r)} {(tr('singolo') if k == 'single' else k)}"
                for k in ("single", "ao5", "ao12") if (r := model.rank_of(k, i))]
        if solve.case in CASES:
            tags.append(CASES[solve.case].name)
        self.detail.set_tags(tags, self.settings.color("pb"), rgba(self.settings.color("pb"), 0.16))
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
        info = analyze_recon(kind, solve.scramble, solve.recon, solve.raw)
        sep = self.settings["decimal_sep"]
        bad = ChartTheme(self.settings["colors"]).bad.name()
        if info.error:
            html = f"<span style='color:{bad}'>{info.error}</span>"
        elif not info.alg.moves:
            html = ""
        else:
            tps = f"{info.tps:.2f}".replace(".", sep)
            html = tr('<b>{0}</b> mosse (STM)  ·  <b>{1}</b> TPS', f'{info.stm}', f'{tps}')
            if not info.solved:
                html += tr("  ·  <span style='color:{0}'>non risolve lo scramble</span>", f'{bad}')
            parts = [f"{comment or tr('riga')}: {n}" for comment, n in info.lines]
            if len(parts) > 1:
                html += "<br>" + "  ·  ".join(parts)
        self.detail.set_recon(True, html, bool(info.alg.moves) and not info.error)

    def _refresh_idle_text(self):
        if self._competition_mode:
            last = self.round.attempts[-1] if self.round and self.round.attempts else None
            self.timer.set_idle_text(format_result(last.value, self.settings["decimal_sep"]) if last else "0.00")
            # un DNF senza tempo (timer non partito) non ha un tempo del timer da mostrare
            raw = format_ms(last.raw, self.settings["millis"], self.settings["decimal_sep"]) if last and last.raw > 0 else ""
            self.manual_raw.setText(raw)
            self.timer_display.set_raw(raw)
            return
        s = self.store.current
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        if s.solves:
            last = s.solves[-1]
            final = format_solve(last.raw, last.penalty, millis, sep)
            raw = format_ms(truncate(last.raw, millis), millis, sep) if last.raw > 0 else ""
        else:
            final = format_ms(0, millis, sep)
            raw = "-"
        self.timer.set_idle_text(final)
        self.manual_raw.setText(raw)
        if self.timer.state != RUNNING:
            self.timer_display.set_raw(raw if s.solves else "")

    def switch_session(self, sid: str):
        if not self._ui_free():
            self.left.combo.setCurrentIndex(self.left.combo.findData(self.store.current_id))
            return
        if sid == self.store.current_id or self._competition_mode:
            return
        target = self.store.find(sid)
        if target is None:
            return

        def change():
            self.store.current_id = sid
            self.store.touch()
            self._load_session(select_last=True)
            self._schedule_store_save()
        if target.kind != self.store.current.kind:
            motion.morph(self.central, change, self._columns)   # timer <-> Algorithm trainer
        else:
            change()

    def change_event(self, event_id: str):
        """Cambio evento: una sessione non mescola mai puzzle diversi. Si resta nella stessa
        modalità Algorithm trainer se l'evento la prevede."""
        cur = self.store.current
        if not self._ui_free() or self.round is not None:
            self.event_combo.setCurrentIndex(self.event_combo.findData(self.current_event().id))
            return
        if self._competition_mode:
            if get_event(event_id).wca:
                self._competition_event = event_id
                self._set_round_ui(False)
            return
        if event_id == cur.event:
            return
        if cur.kind == KIND_TRAINING:
            if not get_event(event_id).training:
                event_id = "333"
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
            self.show_toast(tr('Creata la sessione “{0}”', f'{target.name}'))
        self.store.touch()
        self._load_session(select_last=True)
        self._schedule_store_save()

    def new_session_dialog(self):
        if self._competition_mode or self.round is not None or not self._ui_free():
            return
        from .dialogs import StyledDialog, card
        cur = self.store.current
        kind = cur.kind
        dlg = StyledDialog(self, tr('Nuova sessione Algorithm trainer') if kind == KIND_TRAINING else tr('Nuova sessione'),
                           tr('Nuova sessione del tipo di quella aperta (timer o Algorithm trainer).'),
                           "target" if kind == KIND_TRAINING else "plus", width=460)
        frame, frame_lay = card(margins=(16, 14, 16, 14))
        form = QFormLayout()
        form.setSpacing(10)
        form.setLabelAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        frame_lay.addLayout(form)
        dlg.body.addWidget(frame)
        combo = EventSelector()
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
        form.addRow(tr('Evento'), combo)
        form.addRow(tr('Nome'), name)
        dlg.add_button(tr('Annulla'), "normal", dlg.reject)
        dlg.add_button(tr('Crea'), "primary", dlg.accept)
        name.returnPressed.connect(dlg.accept)
        name.selectAll()
        name.setFocus()
        if dlg.exec() == QDialog.DialogCode.Accepted:
            nm = name.text().strip() or None
            event = combo.currentData()
            if kind == KIND_TRAINING:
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
        if self._competition_mode or not self._ui_free():
            return
        from .dialogs import get_text
        s = self.store.current
        text, ok = get_text(self, tr('Rinomina sessione'), tr('Nuovo nome:'), s.name,
                            f"{get_event(s.event).name}  ·  {len(s.solves)} solve")
        if ok and text.strip():
            s.name = text.strip()
            self._refresh_views()
            self._schedule_store_save()
        self.central.setFocus()

    def delete_session(self):
        if self._competition_mode or not self._ui_free():
            return
        s = self.store.current
        n = len(s.solves)
        msg = (tr('Eliminare la sessione “{0}” ({1})', f'{s.name}', f'{get_event(s.event).name}')
               + (tr(' con {0} tempi', f'{n}') if n else "") + tr("?\n\nL'operazione non si può annullare."))
        if self._confirm(tr('Elimina sessione'), msg, tr('Elimina')):
            self.store.delete_session(s.id)
            # si resta sullo stesso evento e nella stessa modalità, se c'è un'altra sessione
            target = self.store.session_for_event(s.event, s.kind) or self.store.session_for_event(s.event)
            if target is not None:
                self.store.current_id = target.id
            self._load_session(select_last=True)
            self._schedule_store_save()
            self.show_toast(tr('Sessione eliminata'))
        self.central.setFocus()

    # ============================================================================== solve
    def _on_stackmat_state(self, state):
        if not self._competition_mode or self.round is not None:
            self.timer.stackmat_state(state)

    def _on_timer_started(self):
        self.solve_scramble = self.current_scramble() or ""
        self.solve_case = self.current_case() or ""

    def _on_timer_finished(self, raw_ms: int, penalty: int):
        if self.round is not None:
            self._round_attempt(raw_ms, penalty)
            return
        self.add_solve(raw_ms, penalty, self.solve_scramble, self.solve_case)

    def add_solve(self, raw_ms: int, penalty: int, scramble: str, case: str = ""):
        if self._competition_mode:
            return
        if self._frozen:
            # riavvio in corso: i dati sono già passati alla nuova istanza, qui non si salva più
            self.show_toast(tr('Riavvio in corso: tempo non registrato'), 4000)
            return
        first_today = not self.dashboard.has_solves_today()
        s = self.store.current
        solve = Solve(raw=int(raw_ms), penalty=penalty, scramble=scramble,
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
            lines.append(tr('Obiettivo raggiunto!\n') + "\n".join(g["text"] for g in reached))
        if lines:
            # i tipi citati: con un clic sul riquadro si possono togliere dalle notifiche
            self.celebrate("\n".join(lines), [k for k, _ in hits])
        self.dashboard.refresh(celebrate=first_today)
        if self.settings["preview_reset_after_solve"]:
            self.preview.reset_view(animate=True)   # verde davanti, bianco sopra
        self.detail_index = len(s.solves) - 1
        self._next_scramble(s)
        self._refresh_views(refresh_dashboard=False, refresh_model=False)
        self.left.flash_solve(self.detail_index)       # la riga nuova si accende e poi sfuma
        self._schedule_store_save(s.id)

    def _next_scramble(self, session):
        """Dopo una solve: il prossimo scramble dell'evento, o il prossimo caso dell'allenamento."""
        if session.kind != KIND_TRAINING:
            self.scrambles.next(session.event)
            return
        case = self.case_queue.current.get(session.id)
        if case:
            self.scrambles.next(case_channel(case, self.settings["training_top"], self.settings["training_front"]), record_history=False)
        self.case_queue.advance(session, self.settings["training_pick"])
        self._refresh_scramble()

    def _record_hits(self, session) -> list[tuple[str, str]]:
        """Record di sempre (fino a PBn), del giorno, della settimana e del mese."""
        s = self.settings
        periods = [k for k in ("ever", "day", "week", "month") if s["notify_" + k]]
        only_session = s["notify_session_only"]
        pool = [session] if only_session else [x for x in self.store.sessions if x.is_normal]
        return record_hits(pool, session, list(s["notify_kinds"]), periods,
                           ever_label=tr(' della sessione') if only_session else "", rank_max=int(s["pb_rank_max"]),
                           rank_kinds=set(s["notify_rank_kinds"]), millis=s["millis"])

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
                self.show_toast(tr('Errore di salvataggio: {0}', f'{e}'), 5000)
        return reached

    def _manual_submit(self):
        if self._competition_mode and self.round is None:
            return
        text = self.manual_input.text()
        unit = self.settings["int_unit"]
        res = parse_manual(text, unit)
        if res is None:
            self._set_manual_invalid(True)
            t = text.strip()
            # "1.50+": il tempo sarebbe valido, ma non può comprendere i 2 secondi del +2
            short = t.endswith("+") and parse_manual(t[:-1], unit) is not None
            self.show_toast(tr('Con il +2 il tempo deve superare 2 secondi') if short else tr('Tempo non valido'))
            return
        raw, pen = res
        self.manual_input.clear()
        if self._manual_insp is not None:              # penalità dell'ispezione fatta con l'app
            pen = max(pen, self._manual_insp, key=PENALTY_ORDER.get)
            self._manual_insp = None
        if self.round is not None:
            self._round_attempt(raw, pen)
            return
        self.add_solve(raw, pen, self.current_scramble() or "", self.current_case() or "")

    def add_dnf(self) -> bool:
        """DNF senza tempo sullo scramble corrente (tempo del timer 0): serve quando il timer
        non è partito, per esempio con lo Stackmat, e non c'è un tempo a cui dare il DNF.
        In gara è il tentativo, da confermare come gli altri. Solo a timer fermo."""
        scramble = self.current_scramble()
        if not self._ui_free() or not scramble or (self._competition_mode and self.round is None):
            return False
        self._manual_insp = None
        if self.round is not None:
            self._round_attempt(0, PEN_DNF)
        else:
            self.add_solve(0, PEN_DNF, scramble, self.current_case() or "")
        self.central.setFocus()
        return True

    def _on_manual_inspection(self, penalty: int):
        """Manuale con l'ispezione: finita alla partenza; il tempo si scrive dopo."""
        self._manual_insp = penalty
        note = {PEN_PLUS2: tr(' (ispezione oltre 15 s: +2)'), PEN_DNF: tr(' (ispezione oltre 17 s: DNF)')}.get(penalty, "")
        self.show_toast(tr('In corso: scrivi il tempo quando hai finito') + note, 3500)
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
        if pen != PEN_DNF and s.solves[index].raw <= 0:
            # DNF senza tempo: tolto il DNF resterebbe uno 0.00 (e un record finto)
            self.show_toast(tr('DNF senza tempo: non c’è un tempo da ripristinare'), 3500)
            self._refresh_detail()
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
        self.show_toast(tr('Solve eliminata'), 5000, (tr('Annulla'), self.undo_delete))
        self.central.setFocus()

    def undo_delete(self):
        # una solve di una sessione eliminata non si rimette e non finisce tra quelle da rifare
        action = self.undo.undo(lambda sid: self.store.find(sid) is not None)
        if action is None:
            self.show_toast(tr('Niente da annullare'))
            return
        session = self.store.find(action.session_id)
        if session is None:
            self.show_toast(tr("La sessione di quella solve non c'è più"))
            return
        index = min(action.index, len(session.solves))
        session.insert_solve(index, action.solve)
        if session is self.store.current:
            self.detail_index = index
        self._solves_changed(session)
        self.show_toast(tr('Solve rimessa') + ("" if session is self.store.current else f" in “{session.name}”"),
                        3000, (tr('Rifai'), self.redo_delete))

    def redo_delete(self):
        action = self.undo.redo()
        session = self.store.find(action.session_id) if action else None
        index = next((i for i, x in enumerate(session.solves) if x is action.solve), None) if session else None
        if index is None:
            self.show_toast(tr('Niente da rifare'))
            return
        session.delete_solve(index)
        if session is self.store.current:
            self.detail_index = len(session.solves) - 1 if session.solves else None
        self._solves_changed(session)
        self.show_toast(tr('Solve eliminata di nuovo'), 3000, (tr('Annulla'), self.undo_delete))

    def _solves_changed(self, session):
        """Solve aggiunte o tolte (non in coda): viste aggiornate e salvataggio."""
        if session is self.store.current:
            self._refresh_views()
        self._schedule_store_save(session.id)

    def _comment_changed(self):
        if self.detail._loading or self.detail_index is None:
            return
        s = self.store.current
        if 0 <= self.detail_index < len(s.solves):
            s.solves[self.detail_index].comment = self.detail.comment_box.toPlainText()
            self._refresh_time_column()
            self._schedule_store_save(s.id)

    def _refresh_time_column(self):
        """Colonna dei tempi della lista: l'asterisco di commento e ricostruzione."""
        self.left.model.dataChanged.emit(self.left.model.index(0, 1),
                                         self.left.model.index(self.left.model.rowCount() - 1, 1))

    def _recon_changed(self):
        if self.detail._loading or self.detail_index is None:
            return
        s = self.store.current
        if 0 <= self.detail_index < len(s.solves):
            s.solves[self.detail_index].recon = self.detail.recon_box.toPlainText()
            self._refresh_recon_info()
            self._refresh_time_column()
            self._schedule_store_save(s.id)

    def open_replay(self):
        s = self.store.current
        i = self.detail_index
        if i is None or not (0 <= i < len(s.solves)) or not self._ui_free():
            return
        from .replay import ReplayWindow
        solve = s.solves[i]
        kind = get_event(s.event).puzzle
        info = analyze_recon(kind, solve.scramble, solve.recon, solve.raw)
        if info.error or not info.alg.moves:
            return
        time_text = format_solve(solve.raw, solve.penalty, self.settings["millis"], self.settings["decimal_sep"])
        ReplayWindow(self, kind, solve.scramble, info.alg, info.tps, self.preview_colors(),
                     self.settings.puzzle_color("puzzle_body"), self.settings.color("text_muted"),
                     f"solve #{i + 1} · {time_text}").exec()
        self.central.setFocus()

    def _chip_clicked(self, n: int):
        s = self.store.current
        self.show_average_at(f"ao{n}", len(s.solves) - 1, tr('attuale'))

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
        self.show_toast(tr('Copiato negli appunti'))

    def show_stat_details(self, row: str, col: str):
        """Tempi che compongono un valore della tabella (row: "single", "mo3", "ao50"...)."""
        s = self.store.current
        st = s.stats
        if not s.solves or not self._ui_free():
            return
        if row == "single":
            i = st.best("single")[1] if col == "best" else len(s.solves) - 1
            if i >= 0:
                self.show_detail(i)
                self._reveal_detail()
            return
        if col == "best":
            end = st.best(row)[1]
        else:
            end = len(s.solves) - 1
        self.show_average_at(row, end, tr('migliore') if col == "best" else tr('attuale'))

    def show_average_at(self, kind: str, end: int, word: str = ""):
        """Media `kind` ("mo3", "ao5"...) che termina nella solve `end`, con i tempi esclusi
        tra parentesi: dalla tabella delle statistiche o cliccando ao5 / ao12 nella lista."""
        if not self._ui_free():
            return
        s = self.store.current
        st = s.stats
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        n = kind_size(kind)
        val = float(st.series(kind)[end]) if 0 <= end < st.count() else math.nan
        if end < 0 or end + 1 < n or math.isnan(val):
            self.show_toast(tr('Servono almeno {0} solve per {1}', f'{n}', f'{kind}'))
            return
        start = end - n + 1
        vals = st.vals[start:end + 1]
        trimmed = set()
        if kind.startswith("ao"):
            k = trim_count(n)
            order = sorted(range(n), key=lambda j: (vals[j], j))
            trimmed = set(order[:k]) | set(order[n - k:])
        title = f"{kind} {word}".strip() if word else tr('{0} alla solve {1}', f'{kind}', f'{end + 1}')
        lines = [f"{title}: {format_value(val, millis, sep)}",
                 f"solve {start + 1}-{end + 1}" + (tr('  (tra parentesi i tempi esclusi)') if trimmed
                                                   else tr('  (media semplice, nessun tempo escluso)')), ""]
        rows = []
        best_j = min(range(n), key=lambda j: (vals[j], j))
        worst_j = max(range(n), key=lambda j: (vals[j], -j))
        for j in range(n):
            sv = s.solves[start + j]
            t = format_solve(sv.raw, sv.penalty, millis, sep)
            if j in trimmed:
                t = f"({t})"
            lines.append(f"{start + j + 1}. {t}   {sv.scramble}")
            tag = tr('migliore') if j == best_j else tr('peggiore') if j == worst_j else \
                tr('escluso') if j in trimmed else ""
            rows.append({"index": start + j, "time": t, "scramble": sv.scramble, "excluded": j in trimmed,
                         "tag": tag, "tag_pb": j == best_j})
        counted = [float(vals[j]) for j in range(n) if j not in trimmed and math.isfinite(vals[j])]
        sigma = float(np.std(counted)) if len(counted) > 1 else math.nan
        k = trim_count(n) if trimmed else 0
        detail = {
            "kind": kind, "title": title, "value": format_value(val, millis, sep),
            "subtitle": tr('Solve {0}–{1}', f'{start + 1}', f'{end + 1}') + "  ·  " + (
                tr('esclusi {0} tempi per lato, tra parentesi', f'{k}') if k > 1 else
                tr('esclusi il migliore e il peggiore, tra parentesi') if k == 1 else
                tr('media semplice, nessun tempo escluso')),
            "tiles": [(tr('Migliore'), format_value(float(vals[best_j]), millis, sep), self.settings.color("pb")),
                      (tr('Peggiore'), format_value(float(vals[worst_j]), millis, sep), None),
                      (tr('Deviazione (σ)'), format_value(sigma, millis, sep), None),
                      (tr('Esclusi'), f"{2 * k}" if k else "0", None)],
            "rows": rows,
        }
        self.show_detail(end)
        self._text_dialog(tr('Dettaglio {0}', f'{kind}'), "\n".join(lines), detail)

    def _text_dialog(self, title: str, text: str, detail: dict | None = None):
        """Testo da leggere e copiare; con `detail` (i tempi di una media) la finestra ricca."""
        from .dialogs import AverageDialog, TextDialog
        mono = self.settings["scramble_font_family"]
        if detail is not None:
            dlg = AverageDialog(self, detail, text, mono)
            dlg.solve_clicked.connect(self.show_detail)
        else:
            dlg = TextDialog(self, title, text, mono)
        dlg.setWindowTitle(title)
        dlg.exec()
        dlg.deleteLater()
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
        if not self._ui_free() or self._competition_mode:
            return
        s = self.store.current
        if s.kind == KIND_TRAINING:
            self._next_scramble(s)
            return
        self.scrambles.next(s.event)

    def previous_scramble(self):
        if not self._ui_free() or self._competition_mode:
            return
        s = self.store.current
        if s.kind == KIND_TRAINING or not self.scrambles.previous(s.event):
            self.show_toast(tr('Nessuno scramble precedente'))

    # -- modalità concentrazione ----------------------------------------------------------
    def focus_on(self) -> bool:
        """Solo scramble e tempo: colonne laterali e medie nascoste anche da fermo. Non con
        una vista incorporata né in gara, che ha la sua disposizione."""
        return bool(self.settings["focus_mode"]) and self._embedded_view is None and not self._competition_mode

    def _ui_free(self) -> bool:
        """Finestre, menu, cambi di sessione e scorciatoie solo a timer fermo: una finestra o
        un menu aperti durante la solve si prenderebbero il tasto che ferma il timer."""
        return self.timer.state == IDLE

    def _method_clicked(self, method: str):
        if self._ui_free():
            self.settings.set("input_method", method)
        else:
            self.method_seg.set_value(self.settings["input_method"])

    def toggle_focus(self):
        if not self._ui_free() or self._competition_mode:
            # il pulsante si è già acceso o spento da sé: torna come l'impostazione
            self.btn_focus.setChecked(bool(self.settings["focus_mode"]))
            return
        on = not self.settings["focus_mode"]

        def change():
            self.settings.set("focus_mode", on)
            self._apply_context_visibility()
            self.btn_focus.setChecked(on)
        motion.morph(self.central, change, self._columns)
        if on:
            self.show_toast(tr('Modalità concentrazione · F o il pulsante in alto per uscire'), 3200)
        self.central.setFocus()

    def _scramble_tip(self) -> str:
        act = self.settings["scramble_click"]
        click = {"copy": tr('Clic: copia lo scramble'), "next": tr('Clic: nuovo scramble')}.get(act, "")
        return (click + "  ·  " if click else "") + tr('Tasto destro: copia, nuovo o precedente')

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
            self.show_toast(tr('Scramble copiato'))

    def _scramble_menu(self, pos):
        if not self._ui_free():
            return
        m = QMenu(self)
        m.addAction(tr('Copia scramble'), self._copy_scramble)
        m.addAction(tr('Nuovo scramble'), self.reroll)
        m.addAction(tr('Scramble precedente'), self.previous_scramble)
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
        # prima di tutto: dalla pressione della barra le animazioni vanno alla fine e si fermano
        motion.set_busy(state in MOTION_BUSY_STATES)
        if state == INSPECT:
            self._manual_insp = None            # nuova ispezione: quella vecchia non vale più
        timing = state in TIMING_STATES
        if timing:
            self.record_banner.hide()
        hide = timing and self.settings["hide_while_timing"]
        returning = [w for w in (self.left_scroll, self.scramble_bar, self.chips) if w.isHidden()]
        for w in (self.left_scroll, self.scramble_bar, self.chips):
            w.setVisible(not hide)
        self._apply_context_visibility()
        if not timing:
            # finita la solve, quello che era nascosto torna sfumando
            for w in returning:
                if w.isVisible():
                    motion.enter(w, dy=0 if w is self.left_scroll else 8, ms=motion.SLOW)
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
        if state == IDLE and (self._timer_config_pending or self.timer.method != self.effective_method()):
            # impostazioni cambiate, o Stackmat collegato o tolto, durante la solve
            self._configure_timer()
        if state == IDLE:
            self._announce_stackmat()
        self._update_status_line()

    def _on_inspection_alert(self, sec: int):
        mode = self.settings["inspection_alert"]
        if mode == "none":
            return
        self.show_toast(tr('{0} secondi!', f'{sec}'), 1500)
        if mode == "beep":
            self.sounds.beep()
        elif mode == "voice":
            self.sounds.say(tr('Otto secondi') if sec == 8 else tr('Dodici secondi'))

    def _on_stackmat_status(self, code: str, text: str):
        self.stackmat_status = (code, text)
        self._set_stackmat_live(code == "ok" and self._stackmat_listening())
        if code != "ok":
            # ispezione o solve in corso aspettano il segnale ancora per qualche secondo
            self.timer.stackmat_gone()
        self.sm_dot.setStyleSheet(f"background: {STACKMAT_STATUS_COLORS.get(code, '#777')}; border-radius: 5px;")
        self.sm_dot.setToolTip(f"Stackmat: {text}")
        self._update_status_line()
        if self._settings_dialog is not None:
            self._settings_dialog.stackmat_status(code, text)

    def _on_stackmat_lost(self):
        self.show_toast(tr('Segnale dello Stackmat perso: tempo non registrato'), 4000)

    def _on_stackmat_rejected(self, ms: int):
        self.show_toast(tr('Tempo dello Stackmat incoerente con la solve ({0}): non registrato',
                           format_ms(ms, self.settings["millis"], self.settings["decimal_sep"])), 5000)

    def _update_status_line(self):
        if self._competition_mode and self.round is None:
            self.status_line.setText(tr('Le gare vengono salvate nello storico dedicato'))
            return
        s = self.settings
        method = self.effective_method()
        st = self.timer.state
        parts = []
        if method == "stackmat":
            parts.append(f"Stackmat: {self.stackmat_status[1]}")
        elif method == "manual" and self.timer.inspection and st == IDLE:
            parts.append(tr("SPAZIO per l'ispezione, SPAZIO di nuovo quando parti, poi scrivi il tempo"))
        elif method == "space" and st == IDLE:
            hold = float(s["hold_time"])
            if self.timer.inspection:
                parts.append(tr("SPAZIO per iniziare l'ispezione"))
            elif hold > 0:
                parts.append(tr('Tieni premuto SPAZIO finché il tempo diventa verde ({0} s), poi rilascia', f'{hold:g}'))
            else:
                parts.append(tr('Premi e rilascia SPAZIO per partire'))
        elif st in INSPECTION_STATES:
            parts.append(tr('Ispezione: SPAZIO quando parti  ·  Esc annulla') if method == "manual" else
                         tr('Ispezione: tieni premuto SPAZIO e rilascia per partire  ·  Esc annulla'))
        elif st == RUNNING and method == "space":
            key = tr('un tasto qualsiasi') if s["stop_key"] == "any" else tr('SPAZIO')
            parts.append(tr('Premi {0} per fermare', f'{key}'))
        if self._scramble_wait_text:
            parts.append(self._scramble_wait_text)
        self.status_line.setText("   ·   ".join(parts))

    # ============================================================================== tastiera
    def eventFilter(self, obj, ev):
        t = ev.type()
        if t == QEvent.Type.Resize and obj is self.splitter:
            self._arrange_side()
            return False
        if t == QEvent.Type.LayoutRequest and obj is self.detail.frame:
            # il dettaglio ha cambiato altezza (larghezza nuova, altra solve, font): la
            # disposizione si ricontrolla una volta sola, a eventi finiti
            if not self._arrange_pending:
                self._arrange_pending = True
                QTimer.singleShot(0, self._deferred_arrange)
            return False
        if (t == QEvent.Type.WindowDeactivate and obj is self) or (
                t == QEvent.Type.ApplicationStateChange
                and QGuiApplication.applicationState() != Qt.ApplicationState.ApplicationActive):
            # Alt+Tab con la barra premuta: il rilascio non arriverà, il timer non resta armato
            self.timer.release_keys()
            return False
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
                if key == Qt.Key.Key_Escape and self.timer.cancel():
                    self.show_toast(tr('Solve annullata'))      # Stackmat: Esc annulla la solve
                    return True
                return self.timer.key_press(key, is_space)
            if key == Qt.Key.Key_Escape:
                if self.timer.cancel():
                    self._manual_insp = None
                    return True
                if in_text and fw is not self.manual_input:
                    self.central.setFocus()
                    return True
            # scorciatoie solo a riposo: durante ispezione e preparazione i tasti sono del timer
            if self.timer.state in (IDLE, STOPPED) and self._shortcut(ev):
                return True
            if self._competition_mode and self.round is None:
                return is_space
            if is_space and self.settings["input_method"] == "manual" and self.timer.inspection \
                    and fw in (None, self, self.manual_input, self.central):
                # manuale in gara: SPAZIO avvia l'ispezione e segna la partenza
                return self.timer.key_press(key, True)
            if in_text:
                return False
            if (key == Qt.Key.Key_F and not ev.modifiers() and self.timer.state == IDLE
                    and not ev.isAutoRepeat()):
                self.toggle_focus()                 # F: modalità concentrazione
                return True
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
        if self._competition_mode and self.round is None:
            return is_space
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
        if ctrl and not alt and self._competition_mode and key not in (Qt.Key.Key_Comma,):
            return False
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
        from .dialogs import confirm
        return confirm(self, title, text, ok_text)

    def celebrate(self, text, kinds=None):
        """Riquadro dei record sotto lo scramble. Clic: quali record notificare."""
        self._celebration_kinds = list(kinds or [])
        self.record_banner.show_message(text, self.settings["colors"], float(self.settings["notification_seconds"]))

    def show_toast(self, text: str, ms: int = 2600, action: tuple[str, object] | None = None):
        self.toast.show_text(text, self.settings["colors"], ms, action)

    # ============================================================================== gara
    def _event_pb(self, event: str, kind: str) -> float:
        """Record dell'evento nelle sessioni normali (obiettivo proposto in gara)."""
        millis = self.settings["millis"]
        best = math.inf
        for x in self.store.sessions:
            if x.event == event and x.is_normal:
                best = min(best, x.ensure_stats(millis).best(kind)[0] if x.solves else math.inf)
        return best if math.isfinite(best) else math.nan

    def start_competition(self):
        """Prepara un turno senza aprire o creare sessioni."""
        if self.round is not None or not self._ui_free():
            return
        if not self._competition_mode:
            self.change_mode(MODE_COMP)
        from .competition import CompetitionSetupDialog
        event = self._competition_event
        ev = get_event(event)
        target_hint = self._event_pb(event, "ao5" if ev.comp_format == "ao5" else "single")
        dlg = CompetitionSetupDialog(self, event, self.comp_store, self.personal.data.get("name", ""), target_hint)
        if not dlg.exec():
            self.central.setFocus()
            return
        n = ATTEMPTS[ev.comp_format]
        scr = self._reserve_scrambles(event, n + EXTRAS)
        if scr is not None:
            self._begin_round(event, scr[:n], scr[n:], dlg.values)
        self.central.setFocus()

    def _reserve_scrambles(self, event: str, n: int) -> list[str] | None:
        """`n` scramble nuovi per una gara. Se non sono già pronti si aspetta in una
        finestrella modale (timer, evento e modalità restano fermi); None se l'utente annulla."""
        got, box = [], None

        def ready(scr):
            got.append(scr)
            if box is not None:
                box.accept()

        self.scrambles.reserve(event, n, ready)
        if not got:
            from .dialogs import BusyDialog
            box = BusyDialog(self, get_event(event).name, tr('Preparazione degli scramble...'), tr('Annulla'), "flag")
            box.exec()
            box.deleteLater()
        if not got:
            self.scrambles.cancel_reservations()
            return None
        return got[0]

    def _begin_round(self, event: str, scrambles: list[str], extras: list[str], values: dict):
        from .competition import RoundController
        self._competition_mode = True
        self._competition_event = event
        self.round = RoundController(event, scrambles, extras, values["cutoff"], values["limit"], values["name"],
                                     values["round_name"], values["competitor"], values["target"], parent=self,
                                     group=values.get("group", ""), competitor_id=values.get("competitor_id", ""))
        self.round.changed.connect(self._round_changed)
        self._set_round_ui(True)
        self.show_toast(tr('Gara iniziata: tentativo 1'), 3000)

    def _set_round_ui(self, active: bool):
        """In gara evento e sessione restano fissi; il timer ha l'ispezione obbligatoria.
        La pagina della gara e il turno si scambiano con la transizione dei cambi di vista."""
        motion.morph(self.central, lambda: self._apply_round_ui(active), self._columns)

    def _apply_round_ui(self, active: bool):
        self._manual_insp = None
        self.event_combo.setEnabled(not active)
        self.event_combo.setCurrentIndex(self.event_combo.findData(self.current_event().id))
        self._apply_puzzle_colors()
        self.left.combo.setEnabled(not active)
        self._configure_timer()
        self._show_scramble()
        self._refresh_mode_bar()
        self._sync_mode_buttons()
        self._update_status_line()
        self._refresh_idle_text()
        self._apply_context_visibility()
        self.central.setFocus()

    def _round_changed(self):
        self._show_scramble()
        self._refresh_mode_bar()
        self._refresh_idle_text()
        self._apply_context_visibility()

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
        rnd.confirm(dlg.attempt)
        if rnd.finished:
            self._finish_round()
        self.central.setFocus()

    def use_extra_scramble(self) -> bool:
        """Scramble sbagliato (misscramble): prima di partire il tentativo passa al prossimo
        scramble di riserva. Solo a timer fermo: durante ispezione e solve non si cambia."""
        rnd = self.round
        if rnd is None or not self._ui_free() or not rnd.extras_left():
            return False
        if not self._confirm(tr('Scramble sbagliato'),
                             tr('Scartare lo scramble del tentativo {0} e usare una riserva? Ne restano {1}.',
                                f'{rnd.current_label()}', f'{rnd.extras_left()}'), tr('Usa la riserva')):
            return False
        self._manual_insp = None                # scramble nuovo: l'ispezione si rifà
        rnd.redo_with_extra()
        self.show_toast(tr('Tentativo con lo scramble di riserva {0}', f'{rnd.current_label()}'), 3500)
        self.central.setFocus()
        return True

    def _finish_round(self):
        from .competition import RoundResultDialog
        rnd = self.round.to_round()
        self.comp_store.add_round(rnd)
        try:
            self.comp_store.save()
        except OSError as e:
            self.show_toast(tr('Errore di salvataggio: {0}', f'{e}'), 5000)
        self.round = None
        self._set_round_ui(False)
        RoundResultDialog(self, rnd, self.comp_store, self.settings["decimal_sep"]).exec()
        self.central.setFocus()

    def abandon_round(self) -> bool:
        if self.round is None:
            return True
        if not self._ui_free():
            return False
        what = tr('la gara')
        if self.round.attempts and not self._confirm(tr('Abbandona'), tr('Abbandonare {0}? I tentativi fatti non vengono salvati.', f'{what}'), tr('Abbandona')):
            return False
        self.round = None
        self._set_round_ui(False)
        return True

    def open_history(self):
        if not self._ui_free():
            return
        from .competition import HistoryDialog
        HistoryDialog(self, self.comp_store, self.settings["decimal_sep"]).exec()
        self._apply_context_visibility()
        self.central.setFocus()

    def open_settings(self, page: str | None = None):
        if not self._ui_free():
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
        if not self._ui_free() or self._competition_mode:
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

    def open_profile(self, page: str = "records", event: str | None = None, day: int | None = None):
        """Profilo sulla pagina `page`, con l'evento selezionato nella finestra (o `event`);
        `day` (ordinale) apre il riepilogo di quel giorno."""
        if not self._ui_free() or self._competition_mode:
            return
        from .profile import ProfileWindow
        event = event or self.current_event().id
        embedded = self.settings["large_view_mode"] == "embedded"
        if embedded and isinstance(self._embedded_view, ProfileWindow):
            self._embedded_view.set_event(event)
            self._open_profile_page(self._embedded_view, page, day)
            return
        win = ProfileWindow(self, page, embedded=embedded, event=event)
        if day is not None:
            QTimer.singleShot(0, lambda: self._open_profile_page(win, page, day))
        if embedded:
            self._show_embedded_view(win)
        else:
            show_maximized(win, self.screen())
            win.exec()
            win.deleteLater()
            self.central.setFocus()

    @staticmethod
    def _open_profile_page(win, page: str, day: int | None):
        if day is not None and page == "summary":
            if win.data is None:                    # dati in arrivo: il giorno si apre dopo
                win.pending_day = day
            else:
                win.show_day(day)
        else:
            win.show_page(page)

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
        motion.switch_page(host, dy=16)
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
        motion.switch_page(self.central, dy=0)
        self.view_stack.removeWidget(host)
        host.deleteLater()
        self.setWindowTitle(APP_NAME)
        # con la vista aperta la concentrazione era sospesa (focus_on): si rimette
        self._apply_context_visibility()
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
        if self._competition_mode or not self._ui_free():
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
        """Dopo un'importazione o il ripristino di un backup: le solve eliminate prima
        appartengono ai dati vecchi (annullare le duplicherebbe)."""
        self.undo = UndoStack()
        self._session_tops.clear()
        self._tops_cache.clear()
        self._load_session(select_last=True)
        self._apply_context_visibility()            # anche il numero di gare nello storico
        self._schedule_store_save()

    def _schedule_store_save(self, sid: str | None = None):
        """Salvataggio tra poco. `sid`: la sola sessione cambiata (None: tutte, per
        esempio con ordine, nomi o sessioni nuove); le altre restano già pronte in JSON."""
        self.store.mark_dirty(sid)
        self.data_revision += 1
        self._save_store_timer.start()

    def _save_store(self):
        if self._frozen:
            return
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
        self._left_width = int(self.settings["sidebar_width"])
        self._arrange_side()

    def _remember_window_state(self):
        """Geometria e larghezze delle colonne nelle impostazioni (da salvare poi)."""
        self.settings.values["window_geometry"] = bytes(self.saveGeometry().toHex()).decode()
        sizes = self.splitter.sizes()
        self.settings.values["sidebar_width"] = int(self._left_width)
        if self.left.isVisible() and self.right.isVisible() and len(sizes) == 3:
            self.settings.values["detail_width"] = sizes[2]

    def _flush_all(self):
        """Salva subito impostazioni e sessioni e ferma i processi figli (scramble, audio)."""
        self._save_settings_timer.stop()
        self._save_settings()
        self._save_store_timer.stop()
        self._save_pool.shutdown(wait=True)
        try:
            self.store.save()
        except OSError as e:
            self.show_toast(tr('Errore di salvataggio: {0}', f'{e}'), 5000)
        self.stackmat.shutdown()
        self.scrambles.shutdown()

    def closeEvent(self, e):
        if self._embedded_view is not None:
            self._return_to_timer()
        if not self._handed_over:
            # con il passaggio di consegne ha già salvato tutto e la nuova istanza è a schermo
            self._remember_window_state()
            self._frozen = False
            self._flush_all()
        super().closeEvent(e)
        if self._restart and not self._handed_over:
            # la nuova istanza non c'è (o è morta): riavvio classico, dati già salvati
            start_detached(self._launch_args())

    @staticmethod
    def _launch_args(extra=()) -> list[str]:
        """Argomenti per rilanciare l'app, senza il flag del riavvio precedente."""
        args = sys.argv[1:] if getattr(sys, "frozen", False) else [os.path.abspath(sys.argv[0]), *sys.argv[1:]]
        return [a for a in args if not a.startswith(READY_FLAG)] + list(extra)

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
        if not self._revealed:
            self._revealed = True
            motion.fade_window(self, motion.NORMAL)
            # riavvio per scala o lingua: la finestra sostituisce quella vecchia, niente logo
            intro = self.settings["startup_animation"] and motion.active() and not self.ready_file
            if intro:
                self._play_intro()
            else:
                self._columns_enter()
            if self.offer_onboarding and not self.ready_file:
                from .intro import DURATION
                QTimer.singleShot(motion.duration(DURATION) + 250 if intro else 500, self._maybe_onboarding)
        elif self.windowOpacity() < 1.0 and not motion.running(self, "window"):
            self.setWindowOpacity(1.0)
        if self.ready_file:
            # avviata da un'istanza precedente che aspetta per chiudersi: ora può farlo
            path, self.ready_file = self.ready_file, ""
            self.activateWindow()
            self.raise_()
            try:
                with open(path, "w", encoding="utf-8") as f:
                    f.write(str(os.getpid()))
            except OSError:
                pass

    def _maybe_onboarding(self):
        """Benvenuto del primo avvio (ui/onboarding.py): solo se non ci sono ancora solve."""
        if self.settings["onboarding_done"] or self._handed_over:
            return
        if any(s.solves for s in self.store.sessions):
            self.settings.set("onboarding_done", True)      # chi ha già dei tempi non ne ha bisogno
            return
        if self.timer.state != IDLE or QApplication.activeModalWidget() is not None:
            return                                          # occupato: alla prossima apertura
        from .onboarding import OnboardingDialog
        dlg = OnboardingDialog(self)
        dlg.exec()
        dlg.deleteLater()
        self.settings.set("onboarding_done", True)
        self.central.setFocus()

    def _columns(self) -> list[QWidget]:
        return [c for c in (self.left_scroll, self.center_column, self.right) if c.isVisible()]

    def _columns_enter(self):
        """Le tre colonne salgono al loro posto una dopo l'altra."""
        for i, column in enumerate(self._columns()):
            motion.enter(column, dy=18, ms=motion.SLOW + 80, delay=90 * i)

    def _brand_pixmap(self) -> QPixmap:
        """Logo dell'intestazione, nitido anche con la scala di Windows."""
        dpr = self.devicePixelRatioF()
        pm = QPixmap(logo_pixmap(int(math.ceil(24 * dpr))))   # copia: quella in cache resta com'è
        pm.setDevicePixelRatio(dpr)
        return pm

    def _play_intro(self):
        """Logo al centro che poi vola nell'intestazione (ui/intro.py)."""
        from .intro import LOGO, StartupIntro
        brand = self.left.brand_icon
        brand.clear()                           # il logo che vola prende il suo posto

        def done():
            brand.setPixmap(self._brand_pixmap())
        # disegnato ai pixel reali dello schermo (scala di Windows) e con margine per il rimbalzo
        side = int(math.ceil(LOGO * 1.15 * self.devicePixelRatioF()))
        intro = StartupIntro(self.central, brand, logo_pixmap(side),
                             APP_NAME, self.settings["colors"], self._columns_enter, done)
        intro.play()

    def restart_app(self):
        """Riavvia l'app (scala dell'interfaccia e lingua si applicano solo all'avvio) senza
        far sparire la finestra: salva tutto, avvia la nuova istanza e chiude questa solo
        quando quella nuova si è già disegnata. Nel frattempo una finestrella dice che sta
        lavorando (ci vogliono alcuni secondi)."""
        if not self._ui_free() or self._restart:
            return
        self._restart = True
        if self._embedded_view is not None:
            self._return_to_timer()
        self._remember_window_state()
        self._flush_all()
        self._frozen = True                     # da qui scrive su disco solo la nuova istanza
        ready = os.path.join(cache_dir(), f"restart-{os.getpid()}.ready")
        try:
            os.remove(ready)
        except OSError:
            pass
        try:
            child = self._spawn(self._launch_args([READY_FLAG + ready]))
        except OSError as e:
            self.show_toast(tr('Riavvio non riuscito: {0}', f'{e}'), 6000)
            self._frozen = False
            self.close()                        # riavvio classico
            return
        from .dialogs import BusyDialog
        box = BusyDialog(self, APP_NAME, tr('Riavvio in corso…\nCi vogliono pochi secondi: questa finestra si chiude da sola quando quella nuova è pronta.'),
                         icon="reroll")
        box.setWindowModality(Qt.WindowModality.ApplicationModal)
        box.show()
        timer = QTimer(self, interval=100, timeout=self._check_handover)
        self._handover = (child, ready, box, timer, time.monotonic() + HANDOVER_TIMEOUT)
        timer.start()

    @staticmethod
    def _spawn(args: list[str]):
        """Nuova istanza indipendente, avviata come sempre con QProcess: eredita la console o
        ne riceve una invisibile, e così nemmeno i suoi processi figli (scramble, audio)
        aprono finestre di terminale. Un processo senza console gliele farebbe aprire."""
        ok, pid = start_detached(args)
        if not ok:
            raise OSError(tr('impossibile avviare {0}', f'{sys.executable}'))
        return DetachedProcess(pid)

    def _check_handover(self):
        child, ready, _box, _timer, deadline = self._handover
        if os.path.exists(ready):
            self._finish_handover(True)
        elif child.poll() is not None:
            self._finish_handover(False)
        elif time.monotonic() > deadline:
            # viva ma lenta: ci si fida e le si lascia il posto
            self._finish_handover(True)

    def _finish_handover(self, ok: bool):
        _child, ready, box, timer, _deadline = self._handover
        timer.stop()
        box.hide()
        box.deleteLater()
        self._handover = None
        try:
            os.remove(ready)
        except OSError:
            pass
        if ok:
            self._handed_over = True
        else:
            # la nuova istanza è morta prima di mostrarsi: chiudi e riapri come una volta
            self._frozen = False
        self.close()

    def _place_toast(self, toast):
        # sopra le medie ao5/ao12, centrato nella colonna del timer
        x = (self.central.width() - toast.width()) // 2
        y = self.central.height() - toast.height() - 28
        # sopra le medie, o sopra la riga di stato quando le medie sono nascoste (concentrazione)
        anchor = self.chips if self.chips.isVisible() else self.status_line if self.status_line.isVisible() else None
        if anchor is not None:
            top = anchor.mapTo(self.central, anchor.rect().topLeft())
            cx = anchor.mapTo(self.central, anchor.rect().center()).x()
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
        if not self._ui_free():
            return
        if not self._celebration_kinds:          # obiettivo completato: il clic lo chiude
            banner.hide()
            return
        s = self.settings
        m = QMenu(self)
        m.addSection(tr('Notifica i record di'))
        for kind in self._celebration_kinds:
            a = m.addAction(tr('singolo') if kind == "single" else kind)
            a.setCheckable(True)
            a.setChecked(kind in s["notify_kinds"])
            a.toggled.connect(lambda on, k=kind: s.set(
                "notify_kinds", [x for x in s["notify_kinds"] if x != k] + ([k] if on else [])))
        m.addSeparator()
        only = m.addAction(tr('Solo i record della sessione'))
        only.setCheckable(True)
        only.setChecked(bool(s["notify_session_only"]))
        only.toggled.connect(lambda on: s.set("notify_session_only", on))
        m.addAction(tr('Impostazioni delle notifiche...'), lambda: (banner.hide(), self.open_settings("notify")))
        m.addAction(tr('Chiudi'), banner.hide)
        banner.pause()                          # resta aperto mentre si sceglie
        m.exec(pos)
        banner.resume(2000)
