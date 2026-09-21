"""Finestra principale."""

from __future__ import annotations

import math
import os
import struct
import wave

from PyQt6.QtCore import QByteArray, QEvent, QRect, QSize, Qt, QTimer, QUrl
from PyQt6.QtGui import QColor, QFont, QGuiApplication, QPainter, QPixmap
from PyQt6.QtWidgets import (QAbstractSpinBox, QApplication, QButtonGroup, QComboBox, QDialog,
                             QDialogButtonBox, QFormLayout, QHBoxLayout, QInputDialog, QLabel,
                             QLineEdit, QMainWindow, QMessageBox, QPlainTextEdit, QPushButton,
                             QScrollArea, QSizePolicy, QSplitter, QStackedWidget, QTextEdit,
                             QToolButton, QVBoxLayout, QWidget)

from .. import APP_NAME
from ..events import EVENT_ORDER, EVENTS, get_event
from ..model import Solve
from ..paths import data_dir
from ..stats import trim_count
from ..timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_ms, format_solve, parse_manual, truncate
from .audio_input import StackmatInput
from .icons import app_icon, event_icon, ui_icon
from .puzzle_view import PuzzleView
from .scramble_manager import ScrambleManager
from .session_panel import SessionPanel, fmt_value
from .solve_detail import SolveDetail
from .theme import build_stylesheet
from .timer_controller import IDLE, RUNNING, STOPPED, TIMING_STATES, TimerController
from .widgets import ScrambleText, TimerDisplay, panel

METHODS = [("space", "Barra spaziatrice", "keyboard"), ("manual", "Manuale", "manual"),
           ("stackmat", "Stackmat", "stackmat")]


class Central(QWidget):
    """Sfondo della finestra: colore o immagine con opacità."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("Central")
        self.bg = QColor("#15171c")
        self.image: QPixmap | None = None
        self.opacity = 0.35
        self.mode = "cover"
        self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, False)

    def set_background(self, color: str, image_path: str, opacity: int, mode: str):
        self.bg = QColor(color)
        self.image = None
        if image_path and os.path.exists(image_path):
            pm = QPixmap(image_path)
            if not pm.isNull():
                self.image = pm
        self.opacity = opacity / 100.0
        self.mode = mode
        self.update()

    def mousePressEvent(self, e):
        self.setFocus()
        super().mousePressEvent(e)

    def paintEvent(self, _):
        p = QPainter(self)
        p.fillRect(self.rect(), self.bg)
        if self.image is not None:
            p.setOpacity(self.opacity)
            p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
            w, h = self.width(), self.height()
            iw, ih = self.image.width(), self.image.height()
            if self.mode == "tile":
                p.drawTiledPixmap(self.rect(), self.image)
            elif self.mode == "stretch":
                p.drawPixmap(self.rect(), self.image)
            elif self.mode == "center":
                p.drawPixmap((w - iw) // 2, (h - ih) // 2, self.image)
            else:
                k = max(w / iw, h / ih) if self.mode == "cover" else min(w / iw, h / ih)
                tw, th = int(iw * k), int(ih * k)
                p.drawPixmap(QRect((w - tw) // 2, (h - th) // 2, tw, th), self.image)
        p.end()


class MiddleArea(QWidget):
    """Zona centrale: timer al centro, dettaglio della solve in basso a destra.
    Se sopra il dettaglio c'è abbastanza spazio il timer resta centrato,
    altrimenti si sposta a sinistra del dettaglio."""

    def __init__(self, timer_widget: QWidget, detail_widget: QWidget, parent=None):
        super().__init__(parent)
        self.timer_widget = timer_widget
        self.detail_widget = detail_widget
        timer_widget.setParent(self)
        detail_widget.setParent(self)
        self.detail_visible = True

    def relayout(self):
        W, H = self.width(), self.height()
        gap = 12
        if not self.detail_visible or not self.detail_widget.isVisibleTo(self):
            self.timer_widget.setGeometry(0, 0, W, H)
            return
        dw = int(min(460, max(330, W * 0.36)))
        dh = min(H, self.detail_widget.sizeHint().height())
        self.detail_widget.setGeometry(W - dw, H - dh, dw, dh)
        above = H - dh - gap
        if above >= max(220, H * 0.5):
            self.timer_widget.setGeometry(0, 0, W, above)
        else:
            self.timer_widget.setGeometry(0, 0, max(200, W - dw - gap), H)

    def resizeEvent(self, e):
        self.relayout()

    def event(self, e):
        if e.type() == QEvent.Type.LayoutRequest:
            self.relayout()
        return super().event(e)


class DetailScroll(QScrollArea):
    """Scroll area che chiede esattamente l'altezza del contenuto."""

    def __init__(self, inner: QWidget, parent=None):
        super().__init__(parent)
        self.setWidget(inner)
        self.setWidgetResizable(True)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setFrameShape(QScrollArea.Shape.NoFrame)
        inner.installEventFilter(self)

    def eventFilter(self, obj, e):
        if e.type() in (QEvent.Type.LayoutRequest, QEvent.Type.Resize):
            self.updateGeometry()
            p = self.parentWidget()
            if p is not None:
                QTimer.singleShot(0, getattr(p, "relayout", lambda: None))
        return False

    def sizeHint(self):
        w = self.widget()
        return QSize(400, w.sizeHint().height() + 2 if w else 200)


class MainWindow(QMainWindow):
    def __init__(self, settings, store):
        super().__init__()
        self.settings = settings
        self.store = store
        self.setWindowTitle(APP_NAME)
        self.setWindowIcon(app_icon())
        self.setMinimumSize(980, 640)

        from ..paths import cache_dir, scramble_file
        self.scrambles = ScrambleManager(cache_dir(), scramble_file(), self)
        self.timer = TimerController(self)
        self.stackmat = StackmatInput(self)
        self.detail_index: int | None = None       # solve mostrata nel dettaglio
        self.solve_scramble = ""                    # scramble della solve in corso
        self._settings_dialog = None
        self._tts = None
        self._beep = None
        self._stackmat_code = "off"

        self._build()
        self._connect()
        self.apply_settings(None)
        self._load_session(select_last=True)
        self.scrambles.warm_all()
        self._restore_geometry()

        self._save_store_timer = QTimer(self, singleShot=True, interval=400, timeout=self._save_store)
        self._save_settings_timer = QTimer(self, singleShot=True, interval=500, timeout=self._save_settings)
        self._pending_keys: set = set()
        self._apply_timer = QTimer(self, singleShot=True, interval=35, timeout=self._apply_pending)
        self.settings.add_listener(self._on_settings_changed)
        QApplication.instance().installEventFilter(self)
        self.central.setFocus()

    # ============================================================================== costruzione
    def _build(self):
        self.central = Central()
        self.setCentralWidget(self.central)
        root = QHBoxLayout(self.central)
        root.setContentsMargins(14, 14, 14, 14)
        root.setSpacing(0)
        self.splitter = QSplitter(Qt.Orientation.Horizontal)
        self.splitter.setHandleWidth(12)
        self.splitter.setChildrenCollapsible(False)
        root.addWidget(self.splitter)

        # --- sinistra
        self.left = SessionPanel()
        self.left.setMinimumWidth(270)
        self.splitter.addWidget(self.left)

        # --- destra
        right = QWidget()
        rl = QVBoxLayout(right)
        rl.setContentsMargins(0, 0, 0, 0)
        rl.setSpacing(12)
        self.splitter.addWidget(right)
        self.splitter.setStretchFactor(0, 0)
        self.splitter.setStretchFactor(1, 1)

        # barra superiore: comandi + scramble | anteprima
        self.top = panel()
        tl = QHBoxLayout(self.top)
        tl.setContentsMargins(12, 10, 10, 10)
        tl.setSpacing(12)
        tcol = QVBoxLayout()
        tcol.setSpacing(6)
        bar = QHBoxLayout()
        bar.setSpacing(8)
        self.btn_settings = QToolButton()
        self.btn_settings.setToolTip("Impostazioni (Ctrl+,)")
        self.btn_settings.setIconSize(QSize(20, 20))
        self.btn_settings.setFixedSize(36, 32)
        self.btn_settings.setProperty("iconOnly", True)
        bar.addWidget(self.btn_settings)
        self.event_combo = QComboBox()
        self.event_combo.setIconSize(QSize(22, 22))
        self.event_combo.setMinimumWidth(190)
        self.event_combo.setToolTip("Evento")
        for eid in EVENT_ORDER:
            self.event_combo.addItem(EVENTS[eid].name, eid)
        bar.addWidget(self.event_combo)
        bar.addStretch(1)
        self.btn_last = QPushButton(" Ultimo")
        self.btn_last.setToolTip("Torna allo scramble precedente (Ctrl+←)")
        self.btn_reroll = QPushButton(" Reroll")
        self.btn_reroll.setToolTip("Nuovo scramble (Ctrl+→)")
        for b in (self.btn_last, self.btn_reroll):
            b.setIconSize(QSize(16, 16))
            b.setFixedHeight(32)
            bar.addWidget(b)
        tcol.addLayout(bar)
        self.scramble_text = ScrambleText()
        self.scramble_text.setToolTip("Tasto destro: copia lo scramble")
        self.scramble_text.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        tcol.addWidget(self.scramble_text, 1)
        tl.addLayout(tcol, 1)

        self.preview_box = QWidget()
        pv = QVBoxLayout(self.preview_box)
        pv.setContentsMargins(0, 0, 0, 0)
        pv.setSpacing(4)
        self.preview = PuzzleView()
        pv.addWidget(self.preview, 1)
        pbar = QHBoxLayout()
        pbar.setSpacing(4)
        pbar.addStretch(1)
        self.btn_2d = QToolButton()
        self.btn_3d = QToolButton()
        self.btn_2d.setText("2D")
        self.btn_3d.setText("3D")
        self.btn_2d.setToolTip("Net 2D con tutte le facce")
        self.btn_3d.setToolTip("Vista 3D: trascina per ruotare")
        grp = QButtonGroup(self)
        for b in (self.btn_2d, self.btn_3d):
            b.setCheckable(True)
            b.setFixedSize(38, 22)
            b.setStyleSheet("QToolButton { padding: 0px; font-size: 8pt; }")
            grp.addButton(b)
            pbar.addWidget(b)
        pbar.addStretch(1)
        pv.addLayout(pbar)
        tl.addWidget(self.preview_box)
        rl.addWidget(self.top)

        # zona timer
        timer_box = QWidget()
        tb = QVBoxLayout(timer_box)
        tb.setContentsMargins(0, 0, 0, 0)
        tb.setSpacing(4)
        # selettore rapido del metodo di inserimento
        self.method_bar = QWidget()
        mb = QHBoxLayout(self.method_bar)
        mb.setContentsMargins(0, 0, 0, 0)
        mb.setSpacing(0)
        mb.addStretch(1)
        self.method_group = QButtonGroup(self)
        self.method_group.setExclusive(True)
        self.method_buttons = {}
        for i, (mid, label, icon) in enumerate(METHODS):
            b = QToolButton()
            b.setText(label if mid != "space" else "Spazio")
            b.setCheckable(True)
            b.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
            b.setIconSize(QSize(18, 18))
            b.setToolTip(f"Inserimento tempi: {label} (Alt+{i + 1})")
            self.method_group.addButton(b, i)
            self.method_buttons[mid] = b
            mb.addWidget(b)
        mb.addSpacing(8)
        self.sm_dot = QLabel()
        self.sm_dot.setFixedSize(12, 12)
        self.sm_dot.setToolTip("Stato Stackmat")
        mb.addWidget(self.sm_dot)
        mb.addStretch(1)
        sp = self.method_bar.sizePolicy()
        sp.setRetainSizeWhenHidden(True)
        self.method_bar.setSizePolicy(sp)
        tb.addWidget(self.method_bar)
        tb.addStretch(1)
        self.timer_stack = QStackedWidget()
        self.timer_display = TimerDisplay()
        self.timer_stack.addWidget(self.timer_display)
        manual_page = QWidget()
        mp = QVBoxLayout(manual_page)
        mp.setContentsMargins(0, 0, 0, 0)
        mp.addStretch(1)
        mrow = QHBoxLayout()
        mrow.addStretch(1)
        self.manual_input = QLineEdit()
        self.manual_input.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.manual_input.setPlaceholderText("tempo")
        self.manual_input.setMinimumWidth(200)
        self.manual_input.setMaximumWidth(460)
        self.manual_input.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        mrow.addWidget(self.manual_input, 3)
        mrow.addSpacing(18)
        raw_col = QVBoxLayout()
        raw_col.setSpacing(0)
        self.manual_raw_caption = QLabel("tempo grezzo")
        self.manual_raw_caption.setProperty("hint", True)
        self.manual_raw = QLabel("-")
        raw_col.addStretch(1)
        raw_col.addWidget(self.manual_raw_caption)
        raw_col.addWidget(self.manual_raw)
        raw_col.addStretch(1)
        mrow.addLayout(raw_col)
        mrow.addStretch(1)
        mp.addLayout(mrow)
        self.manual_hint = QLabel("Invio per registrare  ·  1234 = 12.34  ·  '+' finale = +2  ·  'dnf' = DNF")
        self.manual_hint.setProperty("hint", True)
        self.manual_hint.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.manual_hint.setWordWrap(True)
        mp.addWidget(self.manual_hint)
        mp.addStretch(1)
        self.timer_stack.addWidget(manual_page)
        self.timer_stack.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        tb.addWidget(self.timer_stack, 6)
        self.avg_line = QLabel()
        self.avg_line.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.avg_line.setProperty("muted", True)
        tb.addWidget(self.avg_line)
        self.status_line = QLabel()
        self.status_line.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.status_line.setProperty("hint", True)
        self.status_line.setWordWrap(True)
        tb.addWidget(self.status_line)
        tb.addStretch(1)
        for w in (self.avg_line, self.status_line):
            sp = w.sizePolicy()
            sp.setRetainSizeWhenHidden(True)
            w.setSizePolicy(sp)

        self.detail = SolveDetail()
        self.detail_scroll = DetailScroll(self.detail.frame)
        self.middle = MiddleArea(timer_box, self.detail_scroll)
        rl.addWidget(self.middle, 1)

        # messaggi temporanei
        self.toast = QLabel(self.central)
        self.toast.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.toast.hide()
        self._toast_timer = QTimer(self, singleShot=True, interval=2600, timeout=self.toast.hide)

        for w in (self.left, self.top, self.detail_scroll):
            sp = w.sizePolicy()
            sp.setRetainSizeWhenHidden(True)
            w.setSizePolicy(sp)
        for w in (self.btn_settings, self.event_combo, self.btn_last, self.btn_reroll,
                  self.btn_2d, self.btn_3d, *self.method_buttons.values()):
            w.setFocusPolicy(Qt.FocusPolicy.NoFocus)

    def _connect(self):
        self.btn_settings.clicked.connect(self.open_settings)
        self.event_combo.activated.connect(lambda i: self.change_event(self.event_combo.itemData(i)))
        self.method_group.idClicked.connect(lambda i: self.settings.set("input_method", METHODS[i][0]))
        self.btn_last.clicked.connect(self.previous_scramble)
        self.btn_reroll.clicked.connect(self.reroll)
        self.btn_2d.clicked.connect(lambda: self.settings.set("preview_mode", "2d"))
        self.btn_3d.clicked.connect(lambda: self.settings.set("preview_mode", "3d"))
        self.scramble_text.clicked.connect(self._scramble_clicked)
        self.scramble_text.customContextMenuRequested.connect(self._scramble_menu)
        self.manual_input.returnPressed.connect(self._manual_submit)
        self.manual_input.textEdited.connect(lambda _: self._set_manual_invalid(False))

        self.left.session_selected.connect(self.switch_session)
        self.left.new_session.connect(self.new_session_dialog)
        self.left.rename_session.connect(self.rename_session)
        self.left.delete_session.connect(self.delete_session)
        self.left.solve_selected.connect(self.show_detail)
        self.left.stats_cell.connect(self.show_stat_details)
        self.left.penalty_request.connect(self.set_penalty)
        self.left.delete_request.connect(self.delete_solve)
        self.left.copy_request.connect(self._copy_solve)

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

    def apply_settings(self, keys):
        s = self.settings
        c = s["colors"]
        all_keys = keys is None
        app = QApplication.instance()
        app.setFont(QFont(s["ui_font_family"], int(s["ui_font_size"])))
        app.setStyleSheet(build_stylesheet(s.values))
        self.central.set_background(c["bg"], s["bg_image"], s["bg_image_opacity"], s["bg_image_mode"])
        icon_color = c["button_text"]
        self.btn_settings.setIcon(ui_icon("gear", icon_color))
        self.btn_last.setIcon(ui_icon("back", icon_color))
        self.btn_reroll.setIcon(ui_icon("reroll", icon_color))
        for mid, _, icon in METHODS:
            self.method_buttons[mid].setIcon(ui_icon(icon, icon_color))
        self.left.set_icons(icon_color)
        self.detail.set_icons(icon_color)
        self._refresh_event_icons()
        # timer
        self.timer_display.configure(s["timer_font_family"], s["timer_font_weight"],
                                     s["timer_seven_segment"], s["timer_size"], c["text_muted"])
        f = self.manual_input.font()
        f.setFamily(s["timer_font_family"])
        f.setPointSize(30)
        self.manual_input.setFont(f)
        rf = self.manual_raw.font()
        rf.setFamily(s["timer_font_family"])
        rf.setPointSize(22)
        self.manual_raw.setFont(rf)
        self.manual_raw.setProperty("muted", True)
        self.scramble_text.configure(s["scramble_font_family"], s["scramble_font_max"], s["scramble_font_min"],
                                     s["scramble_bold"], s["scramble_align"], c["text"], c["text_muted"])
        self.detail.set_fonts(s["scramble_font_family"], s["detail_font_size"])
        # anteprima
        self.preview_box.setVisible(s["preview_show"])
        ps = int(s["preview_size"])
        self.preview_box.setFixedSize(ps, int(ps * 0.72) + 26)
        self.preview.set_mode(s["preview_mode"])
        self.btn_2d.setChecked(s["preview_mode"] == "2d")
        self.btn_3d.setChecked(s["preview_mode"] == "3d")
        self._apply_puzzle_colors()
        # metodo di inserimento
        method = s["input_method"]
        self.method_buttons[method].setChecked(True)
        self.timer_stack.setCurrentIndex(1 if method == "manual" else 0)
        self._configure_timer()
        if all_keys or keys & {"input_method", "stackmat_device", "stackmat_protocol",
                               "stackmat_use_header", "stackmat_channel"}:
            if method == "stackmat":
                self.stackmat.start(s["stackmat_device"], s["stackmat_protocol"],
                                    s["stackmat_use_header"], int(s["stackmat_channel"]))
            else:
                self.stackmat.stop()
        self.sm_dot.setVisible(method == "stackmat")
        if method == "manual":
            self.manual_input.setFocus()
        else:
            if isinstance(QApplication.focusWidget(), QLineEdit) and QApplication.focusWidget() is self.manual_input:
                self.central.setFocus()
        # lista e statistiche
        m = self.left.model
        m.millis, m.sep = s["millis"], s["decimal_sep"]
        m.newest_first = s["list_newest_first"]
        m.highlight_pb = s["highlight_pb"]
        m.pb_color = QColor(c["pb"])
        if not all_keys and keys & {"millis"}:
            self._load_session(select_last=False)
        else:
            self._refresh_views()
        # stili dipendenti da proprietà
        for w in (self.manual_raw,):
            w.style().unpolish(w)
            w.style().polish(w)
        self._update_status_line()
        self.middle.relayout()

    def _apply_puzzle_colors(self):
        s = self.settings
        ev = self.current_event()
        kind = ev.puzzle
        self.preview.set_puzzle(kind)
        if kind == "pyraminx":
            cols = [s.puzzle_color(f"pyra_{f}") for f in ("F", "L", "R", "D")]
        elif kind == "skewb":
            cols = [s.puzzle_color(f"skewb_{f}") for f in "URFDLB"]
        else:
            cols = [s.puzzle_color(f"cube_{f}") for f in "URFDLB"]
        self.preview.set_colors(cols, s.puzzle_color("puzzle_body"))

    def _icon_colors(self):
        s = self.settings
        d = {f: s.puzzle_color(f"cube_{f}") for f in "URFDLB"}
        d["pyraF"] = s.puzzle_color("pyra_F")
        return d

    def _refresh_event_icons(self):
        cols = self._icon_colors()
        for i in range(self.event_combo.count()):
            self.event_combo.setItemIcon(i, event_icon(self.event_combo.itemData(i), cols))

    def _configure_timer(self):
        s = self.settings
        ev = self.current_event()
        self.timer.configure(s["input_method"], s["hold_time"], s["stop_key"], s["timer_update"],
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
        s.stats.recompute(s.solves, self.settings["millis"])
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

    def _refresh_views(self):
        s = self.store.current
        s_colors = self._icon_colors()
        self.left.set_sessions(self.store.sessions, self.store.current_id, s_colors)
        self.left.model.refresh()
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        self.left.stats.update_stats(s.stats, millis, sep, QColor(self.settings.color("pb")))
        if self.settings["show_summary"]:
            mean = s.stats.mean()
            self.left.summary.setText(f"solve: {s.stats.count_ok()}/{s.stats.count()}   ·   "
                                      f"media: {fmt_value(mean, millis, sep)}")
            self.left.summary.show()
        else:
            self.left.summary.hide()
        self.avg_line.setText(f"ao5: {fmt_value(s.stats.avg_current(5), millis, sep)}      "
                              f"ao12: {fmt_value(s.stats.avg_current(12), millis, sep)}")
        self._refresh_detail()
        self._refresh_idle_text()

    def _refresh_detail(self):
        s = self.store.current
        i = self.detail_index
        if i is None or not (0 <= i < len(s.solves)):
            self.detail.show_solve(None, None, "", False, ".")
            self.left.select_solve(None)
        else:
            self.detail.show_solve(s.solves[i], i + 1, get_event(s.event).name,
                                   self.settings["millis"], self.settings["decimal_sep"])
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
        self._idle_final = final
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
            # sessione vuota: diventa la sessione del nuovo evento
            old_name = get_event(cur.event).name
            if cur.name == old_name or cur.name.startswith(old_name + " ("):
                cur.name = self.store.unique_name(get_event(event_id).name)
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
        cols = self._icon_colors()
        for eid in EVENT_ORDER:
            combo.addItem(event_icon(eid, cols), EVENTS[eid].name, eid)
        combo.setCurrentIndex(combo.findData(self.store.current.event))
        name = QLineEdit(self.store.unique_name(self.current_event().name))
        combo.currentIndexChanged.connect(
            lambda i: name.setText(self.store.unique_name(EVENTS[combo.itemData(i)].name)))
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
        s = self.store.current
        solve = Solve(raw=int(raw_ms), penalty=penalty, scramble=scramble)
        s.solves.append(solve)
        s.used = solve.date
        s.stats.append(solve)
        self.detail_index = len(s.solves) - 1
        self.scrambles.next(s.event)
        self._refresh_views()
        self._schedule_store_save()

    def _manual_submit(self):
        text = self.manual_input.text()
        res = parse_manual(text, self.settings["int_unit"])
        if res is None:
            self._set_manual_invalid(True)
            self.show_toast("Tempo non valido")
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
        s.solves[index].penalty = pen
        s.stats.recompute(s.solves, self.settings["millis"])
        self.detail_index = index
        self._refresh_views()
        self._schedule_store_save()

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
        del s.solves[index]
        s.stats.recompute(s.solves, self.settings["millis"])
        self.detail_index = len(s.solves) - 1 if s.solves else None
        self._refresh_views()
        self._schedule_store_save()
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
            self._schedule_store_save()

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
        s = self.store.current
        st = s.stats
        millis, sep = self.settings["millis"], self.settings["decimal_sep"]
        if not s.solves:
            return
        if row == "single":
            i = st.single_best()[1] if col == "best" else len(s.solves) - 1
            if i >= 0:
                self.show_detail(i)
            return
        n = int(row[2:])
        if col == "best":
            val, end = st.avg_best(n)
        else:
            end = len(s.solves) - 1
            val = st.avg_current(n)
        if end < 0 or end + 1 < n or math.isnan(val):
            self.show_toast(f"Servono almeno {n} solve per {row}")
            return
        start = end - n + 1
        vals = st.vals[start:end + 1]
        k = trim_count(n)
        order = sorted(range(n), key=lambda j: (vals[j], j))
        trimmed = set(order[:k]) | set(order[n - k:])
        lines = [f"{row} {'migliore' if col == 'best' else 'attuale'}: {fmt_value(val, millis, sep)}",
                 f"solve {start + 1}-{end + 1} (tra parentesi i tempi esclusi)", ""]
        for j in range(n):
            sv = s.solves[start + j]
            t = format_solve(sv.raw, sv.penalty, millis, sep)
            if j in trimmed:
                t = f"({t})"
            lines.append(f"{start + j + 1}. {t}   {sv.scramble}")
        self.show_detail(end)
        self._text_dialog(f"Dettaglio {row}", "\n".join(lines))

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

    _scramble_wait_text = ""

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
        from PyQt6.QtWidgets import QMenu
        m = QMenu(self)
        m.addAction("Copia scramble", self._copy_scramble)
        m.addAction("Nuovo scramble", self.reroll)
        m.addAction("Scramble precedente", self.previous_scramble)
        m.exec(self.scramble_text.mapToGlobal(pos))

    # ============================================================================== timer
    def _on_timer_display(self, text: str, color_key: str):
        self.timer_display.set_text(text, self.settings.color(color_key))
        if self.timer.state == RUNNING:
            # durante la solve il tempo grezzo coincide con quello del timer: con
            # "nascondi tutto tranne il timer" non lo si ripete
            self.timer_display.set_raw("" if self.settings["hide_while_timing"] else text)

    def _on_timer_state(self, state: str):
        timing = state in TIMING_STATES
        hide = timing and self.settings["hide_while_timing"]
        for w in (self.left, self.top, self.detail_scroll, self.avg_line, self.method_bar):
            w.setVisible(not hide)
        if state == RUNNING:
            self.central.setFocus()
        elif state in (IDLE, STOPPED):
            self._refresh_idle_text()
        self._update_status_line()

    def _on_inspection_alert(self, sec: int):
        mode = self.settings["inspection_alert"]
        if mode == "none":
            return
        self.show_toast(f"{sec} secondi!", 1500)
        if mode == "beep":
            self._play_beep()
        elif mode == "voice":
            self._say("Otto secondi" if sec == 8 else "Dodici secondi")

    def _play_beep(self):
        try:
            from PyQt6.QtMultimedia import QSoundEffect
            if self._beep is None:
                path = os.path.join(data_dir(), "beep.wav")
                if not os.path.exists(path):
                    _write_beep(path)
                self._beep = QSoundEffect(self)
                self._beep.setSource(QUrl.fromLocalFile(path))
                self._beep.setVolume(0.6)
            self._beep.play()
        except Exception:
            QApplication.beep()

    def _say(self, text: str):
        try:
            from PyQt6.QtCore import QLocale
            from PyQt6.QtTextToSpeech import QTextToSpeech
            if self._tts is None:
                self._tts = QTextToSpeech(self)
                self._tts.setLocale(QLocale(QLocale.Language.Italian, QLocale.Country.Italy))
            self._tts.say(text)
        except Exception:
            self._play_beep()

    def _on_stackmat_status(self, code: str, text: str):
        self._stackmat_code = code
        self._stackmat_text = text
        colors = {"ok": "#2ee07a", "nosignal": "#ffb020", "error": "#ff4d5e", "nodevice": "#ff4d5e",
                  "off": "#777777"}
        self.sm_dot.setStyleSheet(f"background: {colors.get(code, '#777')}; border-radius: 6px;")
        self.sm_dot.setToolTip(f"Stackmat: {text}")
        self._update_status_line()
        if self._settings_dialog is not None:
            self._settings_dialog.stackmat_status(code, text)

    def _update_status_line(self):
        s = self.settings
        method = s["input_method"]
        st = self.timer.state
        parts = []
        if method == "stackmat":
            parts.append(f"Stackmat: {getattr(self, '_stackmat_text', 'non attivo')}")
        elif method == "space" and st == IDLE:
            hold = float(s["hold_time"])
            if self.timer.inspection:
                parts.append("SPAZIO per iniziare l'ispezione")
            elif hold > 0:
                parts.append(f"Tieni premuto SPAZIO finché il tempo diventa verde ({hold:g} s), poi rilascia")
            else:
                parts.append("Premi e rilascia SPAZIO per partire")
        elif st in ("inspect", "insp_hold", "insp_ready"):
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
        is_space = key == Qt.Key.Key_Space
        in_text = isinstance(fw, (QLineEdit, QPlainTextEdit, QTextEdit, QAbstractSpinBox))
        timing = self.timer.state in TIMING_STATES or self.timer.state in (STOPPED, "hold", "ready",
                                                                           "insp_pending")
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
            else:
                return False
            return True
        if alt and not ctrl and key in (Qt.Key.Key_1, Qt.Key.Key_2, Qt.Key.Key_3):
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

    def show_toast(self, text: str, ms: int = 2600):
        c = self.settings["colors"]
        self.toast.setText(text)
        self.toast.setStyleSheet(f"background: {c['panel']}; color: {c['text']}; border: 1px solid {c['accent']};"
                                 f" border-radius: 8px; padding: 8px 16px; font-weight: 600;")
        self.toast.adjustSize()
        self.toast.move((self.central.width() - self.toast.width()) // 2, self.central.height() - self.toast.height() - 24)
        self.toast.raise_()
        self.toast.show()
        self._toast_timer.start(ms)

    def open_settings(self):
        if self.timer.state in TIMING_STATES:
            return
        from .settings_dialog import SettingsDialog
        if self._settings_dialog is None:
            self._settings_dialog = SettingsDialog(self)
            self._settings_dialog.setModal(True)
            self._settings_dialog.finished.connect(lambda _: self._settings_closed())
        self._settings_dialog.show()
        self._settings_dialog.raise_()
        self._settings_dialog.activateWindow()
        if self.stackmat.running:
            self._settings_dialog.stackmat_status(self._stackmat_code, getattr(self, "_stackmat_text", ""))

    def _settings_closed(self):
        self._settings_dialog.deleteLater()
        self._settings_dialog = None
        self.central.setFocus()

    def reload_all(self):
        """Dopo un'importazione."""
        self._load_session(select_last=True)
        self._schedule_store_save()

    def _schedule_store_save(self):
        self._save_store_timer.start()

    def _save_store(self):
        try:
            self.store.save()
        except OSError as e:
            self.show_toast(f"Errore di salvataggio: {e}", 5000)

    def _restore_geometry(self):
        g = self.settings["window_geometry"]
        if g:
            try:
                self.restoreGeometry(QByteArray.fromHex(g.encode()))
            except Exception:
                pass
        else:
            self.resize(1320, 820)
        self.splitter.setSizes([int(self.settings["splitter_left"]), 1000])

    def closeEvent(self, e):
        self.settings.values["window_geometry"] = bytes(self.saveGeometry().toHex()).decode()
        self.settings.values["splitter_left"] = self.splitter.sizes()[0]
        self._save_settings()
        self._save_store()
        self.stackmat.stop()
        self.scrambles.shutdown()
        super().closeEvent(e)

    def resizeEvent(self, e):
        super().resizeEvent(e)
        if self.toast.isVisible():
            self.toast.move((self.central.width() - self.toast.width()) // 2,
                            self.central.height() - self.toast.height() - 24)


def _write_beep(path: str):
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
