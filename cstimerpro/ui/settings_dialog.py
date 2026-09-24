"""Finestra delle impostazioni: pagine raggruppate per argomento, con ricerca."""

from __future__ import annotations

import os
import unicodedata

from PyQt6.QtCore import QSize, Qt, QTimer, QUrl, pyqtSignal
from PyQt6.QtGui import QDesktopServices, QFont, QIcon
from PyQt6.QtWidgets import (QAbstractButton, QButtonGroup, QCheckBox, QComboBox, QDialog, QFileDialog,
                             QFontComboBox, QFormLayout, QGridLayout, QHBoxLayout, QLabel, QLineEdit,
                             QDoubleSpinBox, QMessageBox, QProgressBar, QPushButton, QScrollArea,
                             QSizePolicy, QSlider,
                             QSpinBox, QStackedWidget, QVBoxLayout, QWidget)

from .. import APP_NAME, APP_VERSION
from ..model import Store
from ..paths import data_dir
from ..settings import (COLOR_LABELS, DEFAULT_AVERAGES, IMPROVEMENT_REFS, PB_RANK_LIMIT, PUZZLE_COLOR_LABELS,
                        SECTIONS, THEMES, TRAINING_PICKS, UI_SCALES, clean_averages)
from ..timefmt import format_ms
from .audio_input import STACKMAT_STATUS_COLORS, list_input_devices
from .icons import ui_icon
from .puzzle_view import PuzzleView
from .theme import accent_text_color
from .widgets import ColorButton, panel

# (gruppo, [(chiave, titolo, icona)]): ogni chiave ha il suo metodo _page_<chiave>
GROUPS = [
    ("CRONOMETRO", [
        ("timer", "Timer e ispezione", "stopwatch"),
        ("format", "Formato dei tempi", "manual"),
        ("stackmat", "Stackmat", "stackmat"),
        ("modes", "Modalità", "target"),
    ]),
    ("SCHERMATA PRINCIPALE", [
        ("scramble", "Scramble", "reroll"),
        ("preview", "Anteprima e colori del puzzle", "cube3d"),
        ("stats", "Statistiche e grafici", "chart"),
        ("personal", "Il tuo spazio", "dashboard"),
        ("notify", "Notifiche dei record", "bell"),
    ]),
    ("ASPETTO", [
        ("theme", "Tema e colori", "palette"),
        ("background", "Sfondo e pannelli", "image"),
        ("display", "Display del timer", "stopwatch"),
        ("scale", "Scala e testo", "zoom"),
    ]),
    ("ALTRO", [
        ("data", "Dati e backup", "copy"),
        ("keys", "Scorciatoie", "keyboard"),
        ("about", "Informazioni", "info"),
    ]),
]
PAGES = [page for _group, pages in GROUPS for page in pages]
PAGE_KEYS = [p[0] for p in PAGES]

# colori dell'interfaccia divisi per pagina (quelli del timer e dello sfondo stanno altrove)
TIMER_COLOR_KEYS = ["timer_idle", "timer_hold", "timer_ready", "timer_running", "timer_inspect",
                    "timer_inspect_late"]
BACKGROUND_COLOR_KEYS = ["bg", "glow1", "glow2"]
THEME_COLOR_GROUPS = [
    ("PANNELLI E TESTO", ["panel", "panel_border", "panel_alt", "text", "text_muted", "selection"]),
    ("ACCENTI E RECORD", ["accent", "accent2", "pb"]),
    ("PULSANTI E CASELLE", ["button", "button_hover", "button_text", "input_bg", "input_border", "input_text"]),
]


def _norm(text: str) -> str:
    """Minuscole senza accenti, per la ricerca ("velocità" trova anche "velocita")."""
    return "".join(ch for ch in unicodedata.normalize("NFD", text.lower()) if unicodedata.category(ch) != "Mn")


class NavList(QWidget):
    """Colonna di navigazione: intestazioni di gruppo e pagine (pulsanti esclusivi)."""
    selected = pyqtSignal(str)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.lay = QVBoxLayout(self)
        self.lay.setContentsMargins(0, 0, 0, 0)
        self.lay.setSpacing(1)
        self.group = QButtonGroup(self)
        self.group.setExclusive(True)
        self.buttons: dict[str, QPushButton] = {}
        self.headings: list[tuple[QLabel, list[str]]] = []

    def add_group(self, title: str, pages):
        h = QLabel(title)
        h.setProperty("navHeading", True)
        self.lay.addWidget(h)
        keys = []
        for key, label, _icon in pages:
            b = QPushButton(label)
            b.setProperty("nav", True)
            b.setCheckable(True)
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
            b.setIconSize(QSize(17, 17))
            b.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
            b.clicked.connect(lambda _=False, k=key: self.selected.emit(k))
            self.group.addButton(b)
            self.buttons[key] = b
            self.lay.addWidget(b)
            keys.append(key)
        self.headings.append((h, keys))

    def finish(self):
        self.lay.addStretch(1)

    def set_icons(self, normal: str, checked: str):
        for (key, _label, icon) in PAGES:
            ic = QIcon()
            ic.addPixmap(ui_icon(icon, normal).pixmap(34, 34), QIcon.Mode.Normal, QIcon.State.Off)
            ic.addPixmap(ui_icon(icon, checked).pixmap(34, 34), QIcon.Mode.Normal, QIcon.State.On)
            self.buttons[key].setIcon(ic)

    def set_current(self, key: str):
        b = self.buttons.get(key)
        if b is not None:
            b.setChecked(True)

    def set_visible_keys(self, keys: set[str] | None):
        """None: tutte le pagine; altrimenti solo quelle indicate (risultati della ricerca)."""
        for key, b in self.buttons.items():
            b.setVisible(keys is None or key in keys)
        for h, group_keys in self.headings:
            h.setVisible(keys is None or any(k in keys for k in group_keys))

    def visible_keys(self) -> list[str]:
        return [k for k in PAGE_KEYS if not self.buttons[k].isHidden()]


class SettingsDialog(QDialog):
    def __init__(self, main):
        super().__init__(main)
        self.main = main
        self.s = main.settings
        self.setWindowTitle("Impostazioni")
        self.resize(1000, 700)
        self.setMinimumSize(800, 540)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(16, 16, 16, 12)
        lay.setSpacing(10)
        body = QHBoxLayout()
        body.setSpacing(14)
        side = QVBoxLayout()
        side.setSpacing(8)
        self.search = QLineEdit()
        self.search.setPlaceholderText("Cerca un'impostazione…")
        self.search.setClearButtonEnabled(True)
        self.search.addAction(ui_icon("search", self.s.color("text_muted")), QLineEdit.ActionPosition.LeadingPosition)
        self.search.setToolTip("Cerca tra le voci di tutte le pagine (es. “scala”, “ispezione”, “ao50”)")
        side.addWidget(self.search)
        self.nav = NavList()
        nav_scroll = QScrollArea()
        nav_scroll.setWidgetResizable(True)
        nav_scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        nav_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        nav_scroll.setWidget(self.nav)
        side.addWidget(nav_scroll, 1)
        self.no_results = QLabel("Nessuna impostazione trovata")
        self.no_results.setProperty("hint", True)
        self.no_results.setWordWrap(True)
        self.no_results.hide()
        side.addWidget(self.no_results)
        side_host = QWidget()
        side_host.setLayout(side)
        side_host.setFixedWidth(250)
        self.stack = QStackedWidget()
        body.addWidget(side_host)
        body.addWidget(self.stack, 1)
        lay.addLayout(body, 1)
        bottom = QHBoxLayout()
        self.btn_reset_section = QPushButton("Ripristina questa pagina")
        self.btn_reset_all = QPushButton("Ripristina tutto ai valori predefiniti")
        self.btn_reset_all.setProperty("danger", True)
        close = QPushButton("Chiudi")
        close.setDefault(True)
        bottom.addWidget(self.btn_reset_section)
        bottom.addWidget(self.btn_reset_all)
        bottom.addStretch(1)
        bottom.addWidget(close)
        lay.addLayout(bottom)
        close.clicked.connect(self.accept)
        self.btn_reset_section.clicked.connect(self._reset_section)
        self.btn_reset_all.clicked.connect(self._reset_all)
        for group, pages in GROUPS:
            self.nav.add_group(group, pages)
        self.nav.finish()
        c = self.s["colors"]
        self.nav.set_icons(c["text_muted"], accent_text_color(c))
        self.nav.selected.connect(self._page_changed)
        self.search.textChanged.connect(self._filter)
        self._sm_widgets = None
        self._search_cache: dict[str, str] = {}
        self._current = PAGE_KEYS[0]
        self._build_pages()
        self.main.stackmat.level.connect(self._sm_level)
        self.main.stackmat.state.connect(self._sm_state)

    # ------------------------------------------------------------------ struttura
    def _build_pages(self, keep: str | None = None):
        while self.stack.count():
            w = self.stack.widget(0)
            self.stack.removeWidget(w)
            w.deleteLater()
        self._built_pages = set()
        self._search_cache = {}
        for _key in PAGE_KEYS:
            sc = QScrollArea()
            sc.setFrameShape(QScrollArea.Shape.NoFrame)
            sc.setWidgetResizable(True)
            sc.setWidget(QWidget())
            self.stack.addWidget(sc)
        self._page_changed(keep or self._current)
        if self.search.text().strip():
            self._filter(self.search.text())

    def _ensure_built(self, key: str):
        if key in self._built_pages:
            return
        self._built_pages.add(key)
        page = getattr(self, f"_page_{key}")()
        self._align_forms(page)
        self.stack.widget(PAGE_KEYS.index(key)).setWidget(page)

    @staticmethod
    def _align_forms(page: QWidget):
        """Stessa larghezza delle etichette in tutte le sezioni: i controlli di una pagina
        partono tutti dalla stessa colonna."""
        labels = []
        for form in page.findChildren(QFormLayout):
            for row in range(form.rowCount()):
                item = form.itemAt(row, QFormLayout.ItemRole.LabelRole)
                if item is not None and item.widget() is not None:
                    labels.append(item.widget())
        if labels:
            width = max(w.sizeHint().width() for w in labels)
            for w in labels:
                w.setMinimumWidth(width)

    def _page_changed(self, key: str):
        if key not in PAGE_KEYS:
            return
        self._current = key
        self._ensure_built(key)
        self.stack.setCurrentIndex(PAGE_KEYS.index(key))
        self.nav.set_current(key)
        self.btn_reset_section.setEnabled(key in SECTIONS)

    def show_page(self, key: str):
        self._page_changed(key)

    # ------------------------------------------------------------------ ricerca
    def _search_text(self, key: str) -> str:
        """Tutti i testi di una pagina (titoli, etichette, caselle, voci dei menu)."""
        if key not in self._search_cache:
            self._ensure_built(key)
            page = self.stack.widget(PAGE_KEYS.index(key)).widget()
            parts = [dict((k, t) for k, t, _i in PAGES)[key]]
            for w in page.findChildren(QLabel):
                parts.append(w.text())
            for w in page.findChildren(QAbstractButton):
                parts.append(w.text())
            for w in page.findChildren(QComboBox):
                if not isinstance(w, QFontComboBox):
                    parts += [w.itemText(i) for i in range(w.count())]
            self._search_cache[key] = _norm(" ".join(parts))
        return self._search_cache[key]

    def _filter(self, text: str):
        words = _norm(text).split()
        if not words:
            self.nav.set_visible_keys(None)
            self.no_results.hide()
            return
        found = {k for k in PAGE_KEYS if all(w in self._search_text(k) for w in words)}
        self.nav.set_visible_keys(found)
        self.no_results.setVisible(not found)
        if found and self._current not in found:
            self._page_changed(self.nav.visible_keys()[0])

    # ------------------------------------------------------------------ mattoni delle pagine
    @staticmethod
    def _page(title: str, subtitle: str = "") -> tuple[QWidget, QVBoxLayout]:
        w = panel()
        v = QVBoxLayout(w)
        v.setContentsMargins(22, 18, 22, 18)
        v.setSpacing(8)
        t = QLabel(title)
        f = t.font()
        f.setPointSize(f.pointSize() + 6)
        f.setWeight(QFont.Weight.Bold)
        t.setFont(f)
        v.addWidget(t)
        if subtitle:
            st = QLabel(subtitle)
            st.setProperty("hint", True)
            st.setWordWrap(True)
            v.addWidget(st)
        return w, v

    @staticmethod
    def _form(v: QVBoxLayout) -> QFormLayout:
        f = QFormLayout()
        f.setHorizontalSpacing(18)
        f.setVerticalSpacing(10)
        f.setLabelAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        f.setFieldGrowthPolicy(QFormLayout.FieldGrowthPolicy.FieldsStayAtSizeHint)
        v.addLayout(f)
        return f

    def _section(self, v: QVBoxLayout, title: str, hint: str = "") -> QFormLayout:
        """Intestazione di un gruppo di voci nella pagina e il suo modulo."""
        v.addSpacing(10)
        h = QLabel(title)
        h.setProperty("heading", True)
        v.addWidget(h)
        if hint:
            v.addWidget(self._hint(hint))
        return self._form(v)

    # ------------------------------------------------------------------ controlli collegati
    def _combo(self, key, options):
        cb = QComboBox()
        for val, label in options:
            cb.addItem(label, val)
        cur = self.s[key]
        for i in range(cb.count()):
            if cb.itemData(i) == cur:
                cb.setCurrentIndex(i)
        cb.currentIndexChanged.connect(lambda i: self.s.set(key, cb.itemData(i)))
        cb.setMinimumWidth(260)
        return cb

    def _check(self, key, text):
        c = QCheckBox(text)
        c.setChecked(bool(self.s[key]))
        c.toggled.connect(lambda on: self.s.set(key, bool(on)))
        return c

    def _spin(self, key, lo, hi, suffix=""):
        sp = QSpinBox()
        sp.setRange(lo, hi)
        sp.setValue(int(self.s[key]))
        if suffix:
            sp.setSuffix(suffix)
        sp.valueChanged.connect(lambda v: self.s.set(key, int(v)))
        sp.setMinimumWidth(110)
        return sp

    def _slider(self, key, lo, hi, suffix="%"):
        row = QWidget()
        h = QHBoxLayout(row)
        h.setContentsMargins(0, 0, 0, 0)
        sl = QSlider(Qt.Orientation.Horizontal)
        sl.setRange(lo, hi)
        sl.setValue(int(self.s[key]))
        sl.setMinimumWidth(220)
        lab = QLabel(f"{int(self.s[key])}{suffix}")
        lab.setMinimumWidth(48)
        sl.valueChanged.connect(lambda v: (lab.setText(f"{v}{suffix}"), self.s.set(key, int(v))))
        h.addWidget(sl)
        h.addWidget(lab)
        return row

    def _font_combo(self, key, mono=False):
        fc = QFontComboBox()
        if mono:
            fc.setFontFilters(QFontComboBox.FontFilter.MonospacedFonts)
        fc.setCurrentFont(QFont(self.s[key]))
        fc.currentFontChanged.connect(lambda f: self.s.set(key, f.family()))
        fc.setMinimumWidth(260)
        return fc

    @staticmethod
    def _hint(text):
        h = QLabel(text)
        h.setProperty("hint", True)
        h.setWordWrap(True)
        h.setMinimumWidth(400)
        return h

    def _checks_row(self, items) -> QWidget:
        """Più caselle sulla stessa riga: [(chiave, testo)]."""
        row = QWidget()
        h = QHBoxLayout(row)
        h.setContentsMargins(0, 0, 0, 0)
        h.setSpacing(18)
        for key, text in items:
            h.addWidget(self._check(key, text))
        h.addStretch(1)
        return row

    def _kinds_row(self) -> QWidget:
        """Una casella per singolo, mo3 e ogni media della tabella (più quelle già scelte)."""
        chosen = list(self.s["notify_kinds"])
        kinds = ["single", "mo3"] + [f"ao{n}" for n in self.s["stats_averages"]]
        kinds += [k for k in chosen if k not in kinds]
        row = QWidget()
        grid = QGridLayout(row)
        grid.setContentsMargins(0, 0, 0, 0)
        grid.setHorizontalSpacing(18)
        grid.setVerticalSpacing(6)
        boxes = {}

        def changed():
            self.s.set("notify_kinds", [k for k, b in boxes.items() if b.isChecked()])

        for i, kind in enumerate(kinds):
            b = QCheckBox("singolo" if kind == "single" else kind)
            b.setChecked(kind in chosen)
            b.toggled.connect(changed)
            boxes[kind] = b
            grid.addWidget(b, i // 5, i % 5)
        return row

    def _color_grid(self, v: QVBoxLayout, keys: list[str]):
        grid = QGridLayout()
        grid.setHorizontalSpacing(14)
        grid.setVerticalSpacing(8)
        for i, key in enumerate(keys):
            r, c = divmod(i, 2)
            btn = ColorButton(self.s.color(key))
            btn.color_changed.connect(lambda col, k=key: self.s.set_color(k, col))
            grid.addWidget(btn, r, c * 2)
            grid.addWidget(QLabel(COLOR_LABELS.get(key, key)), r, c * 2 + 1)
        grid.setColumnStretch(1, 1)
        grid.setColumnStretch(3, 1)
        v.addLayout(grid)

    # ================================================================== CRONOMETRO
    def _page_timer(self):
        w, v = self._page("Timer e ispezione", "Come parte e come si ferma il timer, e cosa mostra mentre "
                                                "risolvi.")
        f = self._section(v, "AVVIO E STOP")
        f.addRow("Inserimento tempi", self._combo("input_method", [
            ("space", "Timer (barra spaziatrice o Stackmat)"), ("manual", "Manuale (digitando il tempo)")]))
        f.addRow("", self._hint("Con “Timer” si usa la barra spaziatrice; se colleghi uno Stackmat al "
                                "microfono l'app se ne accorge e prende i tempi da lì (pagina Stackmat)."))
        f.addRow("Tenere premuta la barra per", self._combo("hold_time", [
            (0.0, "0 s (parte al rilascio)"), (0.3, "0,3 s (come csTimer)"), (0.55, "0,55 s"), (1.0, "1 s")]))
        f.addRow("Fermare il timer con", self._combo("stop_key", [
            ("any", "Qualsiasi tasto"), ("space", "Solo la barra spaziatrice")]))

        f = self._section(v, "ISPEZIONE WCA")
        f.addRow("Ispezione", self._check("inspection", "15 secondi di ispezione (+2 oltre 15 s, DNF oltre 17 s)"))
        f.addRow("", self._hint("L'ispezione non si applica mai al 3x3 Blindfolded. Con l'inserimento manuale "
                                "SPAZIO avvia i 15 secondi e SPAZIO di nuovo segna la partenza: la penalità "
                                "dell'ispezione si aggiunge al tempo che scrivi."))
        f.addRow("Avviso a 8 s e 12 s", self._combo("inspection_alert", [
            ("none", "Nessuno"), ("visual", "Solo a schermo"), ("beep", "Suono"), ("voice", "Voce")]))

        f = self._section(v, "DURANTE LA SOLVE")
        f.addRow("Al posto del tempo mostra", self._combo("timer_update", [
            ("realtime", "Il tempo che scorre"), ("0.1", "Il tempo, solo ai decimi"),
            ("seconds", "Il tempo, solo i secondi"), ("solve", "La scritta “solve” (tempo nascosto)"),
            ("none", "Niente")]))
        f.addRow("", self._hint("Il tempo compare comunque appena fermi il timer. Nasconderlo aiuta a non "
                                "distrarsi durante la solve."))
        f.addRow("Schermata", self._check("hide_while_timing", "Nascondi tutto tranne il timer"))
        v.addStretch(1)
        return w

    def _page_format(self):
        w, v = self._page("Formato dei tempi", "Come vengono scritti i tempi e come si inseriscono a mano.")
        f = self._section(v, "VISUALIZZAZIONE")
        f.addRow("Precisione", self._check("millis", "Usa i millesimi (0.001) invece dei centesimi"))
        f.addRow("Separatore decimale", self._combo("decimal_sep", [(".", "Punto (12.34)"), (",", "Virgola (12,34)")]))
        f.addRow("Percentuali", self._check("pct_decimals", "Con due decimali (83,33%)"))
        f.addRow("", self._hint("Senza, le percentuali non hanno decimali (83%): statistiche del grafico, "
                                "Profilo, Riepilogo e “Rispetto al solito”."))

        f = self._section(v, "INSERIMENTO MANUALE")
        f.addRow("Numero senza separatore", self._combo("int_unit", [
            ("cs", "Ultime due cifre = centesimi (1234 = 12.34)"),
            ("s", "Secondi (12 = 12.00)"), ("ms", "Millisecondi (12340 = 12.34)")]))
        f.addRow("", self._hint("Sono accettati sempre sia il punto sia la virgola. Con il “+” finale il "
                                "tempo scritto comprende già il +2: 16.48+ vale 16.48 con 14.48 sul timer. "
                                "“dnf” registra un DNF. Nelle sessioni a fasi si scrive la durata di ogni fase, "
                                "separate da uno spazio (1.82 5.20 2.10 3.05); un “+” finale aggiunge il +2."))
        f.addRow("", self._hint("Una solve eliminata si rimette con “Annulla” nell'avviso o con Ctrl+Z "
                                "(Ctrl+Y la elimina di nuovo)."))
        v.addStretch(1)
        return w

    def _page_modes(self):
        w, v = self._page("Modalità", "Tempi divisi, allenamento dei casi, gara e sfide: si scelgono con la "
                                      "tendina “Modalità” a sinistra.")
        f = self._section(v, "TEMPI DIVISI")
        f.addRow("", self._hint("Una sessione a parte per ogni evento, con le sue fasi (Cross · F2L · OLL · PLL, "
                                "Cross · F2L · LSLL o nomi tuoi, dal pulsante “Fasi…”). Durante la solve premi un "
                                "tasto alla fine di ogni fase: l'ultima pressione ferma il timer. I record valgono "
                                "solo dentro la sessione."))
        f = self._section(v, "ALLENAMENTO CASI")
        f.addRow("Prossimo caso", self._combo("training_pick", list(TRAINING_PICKS.items())))
        f.addRow("", self._hint("OLL e PLL per 3x3 e 3x3 One-Handed, CLL per il 2x2. Gli scramble sono random-state "
                                "e si applicano con il giallo sopra e il verde davanti; il nome del caso compare "
                                "a timer fermo. Le solve di allenamento non contano per record, notifiche e "
                                "Profilo (contano per la streak)."))
        f = self._section(v, "GARA E SFIDE")
        f.addRow("", self._hint("Media di 5 con ispezione obbligatoria (migliore di 3 per il 3BLD), cutoff e tempo "
                                "limite come nelle gare WCA, conferma di ogni tentativo e 2 scramble di riserva "
                                "(anche con l'inserimento manuale l'ispezione si fa con l'app). Le gare non entrano "
                                "nelle sessioni: finiscono nello storico."))
        history = QPushButton("Storico delle gare...")
        history.clicked.connect(self.main.open_history)
        f.addRow("", history)
        v.addStretch(1)
        return w

    def _page_stackmat(self):
        w, v = self._page("Stackmat", "Timer per speedcubing collegato con un cavo jack 3,5 mm all'ingresso "
                                      "microfono (SpeedStacks Gen2-Gen5, QiYi Speedcube Timer e compatibili).")
        f = self._section(v, "RILEVAMENTO")
        f.addRow("Automatico", self._check("stackmat_auto", "Ascolta il microfono e usa lo Stackmat appena "
                                                            "è collegato"))
        f.addRow("", self._hint("Funziona con il metodo “Timer”: senza Stackmat resta la barra spaziatrice. "
                                "Il microfono resta in ascolto (Windows mostra l'icona del microfono in uso); "
                                "togli la spunta se non usi uno Stackmat."))
        f = self._section(v, "COLLEGAMENTO")
        dev_row = QWidget()
        dh = QHBoxLayout(dev_row)
        dh.setContentsMargins(0, 0, 0, 0)
        self.dev_combo = QComboBox()
        self.dev_combo.setMinimumWidth(300)
        refresh = QPushButton("Aggiorna")
        dh.addWidget(self.dev_combo)
        dh.addWidget(refresh)
        self._fill_devices()
        self.dev_combo.currentIndexChanged.connect(
            lambda i: self.s.set("stackmat_device", self.dev_combo.itemData(i) or ""))
        refresh.clicked.connect(self._fill_devices)
        f.addRow("Dispositivo di ingresso", dev_row)
        f.addRow("Protocollo", self._combo("stackmat_protocol", [
            ("stackmat", "Stackmat (SpeedStacks, QiYi, YJ...)"), ("moyu", "MoYu timer")]))
        f.addRow("Canale audio", self._combo("stackmat_channel", [(0, "Sinistro / mono"), (1, "Destro")]))
        f.addRow("Stato del timer", self._check("stackmat_use_header",
                                                "Usa le informazioni di stato inviate dal timer (consigliato)"))
        # stato della connessione
        f = self._section(v, "STATO")
        box = QWidget()
        g = QGridLayout(box)
        g.setContentsMargins(0, 6, 0, 0)
        g.setHorizontalSpacing(10)
        self.sm_dot = QLabel()
        self.sm_dot.setFixedSize(14, 14)
        self.sm_text = QLabel("-")
        self.sm_text.setWordWrap(True)
        self.sm_time = QLabel("-")
        tf = self.sm_time.font()
        tf.setPointSize(tf.pointSize() + 8)
        tf.setWeight(QFont.Weight.Bold)
        self.sm_time.setFont(tf)
        self.sm_level = QProgressBar()
        self.sm_level.setRange(0, 100)
        self.sm_level.setTextVisible(False)
        self.sm_level.setFixedHeight(10)
        g.addWidget(self.sm_dot, 0, 0)
        g.addWidget(self.sm_text, 0, 1)
        g.addWidget(QLabel("Tempo letto"), 1, 1)
        g.addWidget(self.sm_time, 2, 1)
        g.addWidget(QLabel("Livello del segnale"), 3, 1)
        g.addWidget(self.sm_level, 4, 1)
        f.addRow("Connessione", box)
        self.sm_activate = QPushButton("Attiva il rilevamento dello Stackmat")
        self.sm_activate.clicked.connect(lambda: (self.s.set("input_method", "space"),
                                                  self.s.set("stackmat_auto", True)))
        f.addRow("", self.sm_activate)
        self._sm_widgets = True
        self.stackmat_status(*self.main.stackmat_status)
        v.addSpacing(8)
        v.addWidget(self._hint(
            "Suggerimenti: usa un cavo jack 3,5 mm (TRS) dalla porta dati del timer all'ingresso microfono; "
            "sui portatili con presa combinata cuffie/microfono serve un adattatore o una scheda audio USB. "
            "In Windows disattiva i miglioramenti audio e la soppressione del rumore del microfono e "
            "consenti alle app desktop di usare il microfono (Impostazioni > Privacy > Microfono). "
            "Il tempo viene registrato quando il timer si ferma; con l'ispezione attiva, appoggiare una "
            "mano sul timer azzerato (o premere SPAZIO) avvia i 15 secondi."))
        v.addStretch(1)
        return w

    def _fill_devices(self):
        cur = self.s["stackmat_device"]
        self.dev_combo.blockSignals(True)
        self.dev_combo.clear()
        self.dev_combo.addItem("Predefinito di sistema", "")
        for dev_id, desc in list_input_devices():
            self.dev_combo.addItem(desc, dev_id)
        idx = max(0, self.dev_combo.findData(cur))
        self.dev_combo.setCurrentIndex(idx)
        self.dev_combo.blockSignals(False)

    def stackmat_status(self, code: str, text: str):
        if not self._sm_widgets:
            return
        try:
            self.sm_dot.setStyleSheet(f"background: {STACKMAT_STATUS_COLORS.get(code, '#777')}; border-radius: 7px;")
            self.sm_text.setText(text)
            self.sm_activate.setVisible(not (self.s["input_method"] == "space" and self.s["stackmat_auto"]))
        except RuntimeError:
            pass

    def _sm_level(self, lv: float):
        if self._sm_widgets:
            try:
                self.sm_level.setValue(int(lv * 100))
            except RuntimeError:
                pass

    def _sm_state(self, st):
        if not self._sm_widgets:
            return
        try:
            if not st.on:
                self.sm_time.setText("-")
                return
            heads = {" ": "in corsa", "S": "fermo", "I": "azzerato", "A": "pronto", "L": "mano sinistra",
                     "R": "mano destra", "C": "due mani"}
            t = format_ms(st.time_ms, st.unit == 1, self.s["decimal_sep"])
            self.sm_time.setText(f"{t}   ({heads.get(st.head, st.head)})")
        except RuntimeError:
            pass

    # ================================================================== SCHERMATA PRINCIPALE
    def _page_scramble(self):
        w, v = self._page("Scramble", "Aspetto dello scramble sopra al timer.")
        f = self._section(v, "TESTO")
        f.addRow("Font", self._font_combo("scramble_font_family"))
        f.addRow("Grassetto", self._check("scramble_bold", "Scramble in grassetto"))
        f.addRow("Dimensione massima", self._spin("scramble_font_max", 8, 60, " pt"))
        f.addRow("Dimensione minima", self._spin("scramble_font_min", 6, 40, " pt"))
        f.addRow("", self._hint("Lo scramble resta su una riga riducendo il font fino alla dimensione minima; "
                                "va a capo solo se non c'è altro modo."))
        f.addRow("Allineamento", self._combo("scramble_align", [
            ("left", "A sinistra"), ("center", "Centrato"), ("right", "A destra")]))
        f = self._section(v, "INTERAZIONE")
        f.addRow("Clic sullo scramble", self._combo("scramble_click", [
            ("none", "Nessuna azione"), ("copy", "Copia negli appunti"), ("next", "Nuovo scramble")]))
        f.addRow("", self._hint("Con il tasto destro sullo scramble puoi sempre copiarlo o cambiarlo."))
        v.addStretch(1)
        return w

    def _page_preview(self):
        w, v = self._page("Anteprima e colori del puzzle",
                          "Il puzzle scramblato accanto al tempo, prima di partire.")
        f = self._section(v, "ANTEPRIMA")
        f.addRow("Anteprima", self._check("preview_show", "Mostra il puzzle scramblato accanto al tempo"))
        f.addRow("Vista predefinita", self._combo("preview_mode", [("3d", "3D ruotabile"), ("2d", "Net 2D")]))
        f.addRow("Dimensione", self._slider("preview_size", 60, 150))
        f.addRow("Rotazione 3D", self._check("preview_spin", "Ruota lentamente a riposo"))
        f.addRow("Dopo ogni solve", self._check("preview_reset_after_solve",
                                                "Torna alla vista iniziale (verde davanti, bianco sopra)"))
        f.addRow("Velocità di rotazione", self._spin("preview_spin_speed", 1, 30, " °/s"))

        f = self._section(v, "FRECCE DIREZIONALI")
        f.addRow("Frecce ← → ↑ ↓", self._check("preview_arrows", "Portano davanti la faccia successiva "
                                                                   "dell'anteprima 3D"))
        f.addRow("Durata dell'animazione", self._spin("preview_arrow_ms", 0, 2000, " ms"))
        pause = QDoubleSpinBox()
        pause.setRange(0.0, 60.0)
        pause.setSingleStep(0.5)
        pause.setDecimals(1)
        pause.setSuffix(" s")
        pause.setValue(float(self.s["preview_arrow_pause"]))
        pause.setMinimumWidth(110)
        pause.valueChanged.connect(lambda val: self.s.set("preview_arrow_pause", float(val)))
        f.addRow("Pausa della rotazione", pause)
        f.addRow("", self._hint("Ogni freccia porta la faccia successiva in quella direzione perfettamente "
                                "davanti e dritta, con il giro più corto (più o meno di 90° secondo come è "
                                "girato il puzzle) e un'animazione che rallenta alla fine. Con → arriva la "
                                "faccia di destra, con ← quella di sinistra, con ↑ quella di sopra e con ↓ "
                                "quella di sotto. Dopo una freccia la rotazione "
                                "automatica resta ferma per il tempo indicato (0 = riparte subito). Le frecce "
                                "non fanno nulla mentre scrivi in una casella di testo."))

        v.addSpacing(10)
        h = QLabel("COLORI DEI PUZZLE")
        h.setProperty("heading", True)
        v.addWidget(h)
        v.addWidget(self._hint("Schema WCA: bianco sopra e verde davanti per cubi e Skewb; Pyraminx con giallo "
                               "sotto e verde davanti; Megaminx come TNoodle. Lo Square-1 usa i colori del cubo "
                               "con il giallo sopra e il rosso davanti, come le immagini ufficiali."))
        prev_row = QHBoxLayout()
        self._previews = []
        for kind, label in (("cube3", "Cubo"), ("skewb", "Skewb"), ("pyraminx", "Pyraminx"),
                            ("megaminx", "Megaminx"), ("clock", "Clock")):
            col = QVBoxLayout()
            pv = PuzzleView()
            pv.setFixedSize(128, 104)
            pv.set_puzzle(kind)
            col.addWidget(pv)
            lab = QLabel(label)
            lab.setAlignment(Qt.AlignmentFlag.AlignCenter)
            lab.setProperty("hint", True)
            col.addWidget(lab)
            prev_row.addLayout(col)
            self._previews.append((kind, pv))
        prev_row.addStretch(1)
        v.addLayout(prev_row)
        self._update_previews()
        grid = QGridLayout()
        grid.setHorizontalSpacing(14)
        grid.setVerticalSpacing(8)
        for i, key in enumerate(PUZZLE_COLOR_LABELS):
            r, c = divmod(i, 2)
            btn = ColorButton(self.s.puzzle_color(key))
            btn.color_changed.connect(lambda col, k=key: self._set_puzzle_color(k, col))
            grid.addWidget(btn, r, c * 2)
            grid.addWidget(QLabel(PUZZLE_COLOR_LABELS[key]), r, c * 2 + 1)
        grid.setColumnStretch(1, 1)
        grid.setColumnStretch(3, 1)
        v.addLayout(grid)
        v.addStretch(1)
        return w

    def _set_puzzle_color(self, key, col):
        pc = dict(self.s["puzzle_colors"])
        pc[key] = col
        self.s.set("puzzle_colors", pc)
        self._update_previews()

    def _update_previews(self):
        for kind, pv in self._previews:
            pv.set_colors(self.s.puzzle_face_colors(kind), self.s.puzzle_color("puzzle_body"))

    def _page_stats(self):
        w, v = self._page("Statistiche e grafici", "Lista dei tempi, tabella delle medie e grafici della "
                                                    "colonna sinistra.")
        f = self._section(v, "LISTA DEI TEMPI")
        f.addRow("Ordine", self._check("list_newest_first", "Tempi più recenti in alto"))
        f.addRow("Record personali", self._check("highlight_pb", "Evidenzia i PB nella lista"))

        f = self._section(v, "TABELLA DELLE STATISTICHE")
        f.addRow("Riepilogo", self._check("show_summary", "Mostra numero di solve e media della sessione"))
        avg_row = QWidget()
        ah = QHBoxLayout(avg_row)
        ah.setContentsMargins(0, 0, 0, 0)
        self.avg_edit = QLineEdit(", ".join(str(n) for n in self.s["stats_averages"]))
        self.avg_edit.setMinimumWidth(260)
        self.avg_edit.setToolTip("Numeri di solve delle medie aoN, separati da virgole (da 3 in su)")
        self.avg_edit.editingFinished.connect(self._averages_edited)
        default = QPushButton("Predefinite")
        default.setToolTip(", ".join(f"ao{n}" for n in DEFAULT_AVERAGES))
        default.clicked.connect(lambda: self._set_averages(list(DEFAULT_AVERAGES)))
        ah.addWidget(self.avg_edit)
        ah.addWidget(default)
        f.addRow("Medie aoN mostrate", avg_row)
        f.addRow("", self._hint("Singolo e mo3 (media semplice di 3) ci sono sempre. Nella tabella puoi "
                                "aggiungere una media con il + in alto a destra e toglierla con la × che "
                                "compare passandoci sopra."))
        f.addRow("", self._hint(
            "Esclusioni: fino ad ao12 si tolgono il tempo migliore e il peggiore; oltre, il 5% più veloce e il "
            "5% più lento (ao25: 2, ao50: 3, ao100: 5, ao1000: 50). Un DNF conta come il tempo peggiore: se "
            "i DNF sono più degli esclusi la media è DNF. In mo3 basta un DNF."))

        f = self._section(v, "GRAFICI")
        f.addRow("Grafico piccolo", self._check("chart_show", "Mostra il grafico dell'andamento sotto la lista "
                                                             "dei tempi"))
        f.addRow("Linea di tendenza", self._check("chart_trend", "Mostra la retta di tendenza nei grafici "
                                                                 "della sessione e dell'andamento"))
        f.addRow("Grafico grande e Profilo", self._combo("large_view_mode", [
            ("embedded", "Nella finestra principale"),
            ("window", "In finestre separate")]))
        f.addRow("", self._hint("Le finestre separate si aprono ingrandite, con la normale barra del titolo; "
                                "F11 passa allo schermo intero. La scelta vale dalla prossima apertura."))
        v.addStretch(1)
        return w

    def _set_averages(self, avgs: list[int]):
        self.s.set("stats_averages", avgs)
        self.avg_edit.setText(", ".join(str(n) for n in self.s["stats_averages"]))

    def _averages_edited(self):
        text = self.avg_edit.text().replace("ao", " ").replace(";", ",")
        nums = []
        for part in text.replace(",", " ").split():
            if part.isdigit():
                nums.append(int(part))
        avgs = clean_averages(nums)
        self._set_averages(avgs if avgs is not None else list(self.s["stats_averages"]))

    def _page_personal(self):
        w, v = self._page("Il tuo spazio", "I riquadri in basso a destra: streak, confronto con il solito, "
                                           "attività e obiettivi.")
        f = self._section(v, "RIQUADRI")
        f.addRow("Spazio personale", self._check("dashboard_show", "Mostra i riquadri"))
        b = QPushButton("Scegli e riordina i riquadri…")
        b.clicked.connect(self.main.dashboard.customize)
        f.addRow("", b)

        f = self._section(v, "RISPETTO AL SOLITO")
        f.addRow("Confronta la media di oggi con", self._combo("improvement_ref", [
            (k, "Il giorno precedente con solve" if k == "prev_day" else label[0].upper() + label[1:])
            for k, (label, _text) in IMPROVEMENT_REFS.items()]))
        f.addRow("", self._hint("Media dei tempi validi (DNF esclusi) dell'evento corrente, di tutte le "
                                "sessioni. Il riquadro scrive sempre con cosa sta confrontando; si può cambiare "
                                "anche con il clic destro sul riquadro."))

        f = self._section(v, "STREAK")
        f.addRow("Animazione", self._check("streak_animation", "Anima la fiammella"))

        f = self._section(v, "PROFILO")
        b = QPushButton("Modifica profilo e obiettivi…")
        b.clicked.connect(lambda: self.main.dashboard.open_personal())
        f.addRow("Profilo e obiettivi", b)
        v.addStretch(1)
        return w

    def _page_notify(self):
        w, v = self._page("Notifiche dei record", "Il messaggio che compare in alto quando batti un record.")
        f = self._section(v, "DOPO UNA SOLVE")
        f.addRow("Notifiche", self._check("notify_records", "Mostra una notifica quando batti un record"))
        f.addRow("Record da segnalare", self._kinds_row())
        f.addRow("Periodi", self._checks_row([("notify_ever", "Di sempre (PB)"), ("notify_day", "Del giorno"),
                                              ("notify_week", "Della settimana"), ("notify_month", "Del mese")]))
        f.addRow("", self._hint("Esempi: “Nuovo PB ao5!” quando batti il record di sempre, “Miglior ao12 della "
                                "settimana!” quando è la migliore da lunedì. Il primo valore di un periodo e i "
                                "pareggi non contano. Un clic sul riquadro della notifica permette di togliere "
                                "subito una media."))
        f.addRow("Ambito", self._check("notify_session_only", "Solo i record della sessione corrente"))
        f.addRow("Classifica dei PB", self._spin("pb_rank_max", 1, PB_RANK_LIMIT))
        f.addRow("", self._hint("Fino a che posizione segnalare i record di sempre: con 5 una solve che diventa "
                                "la terza migliore di sempre fa comparire “PB3 singolo!”, e nella lista dei tempi "
                                "l'etichetta PB, PB2… PB5 accanto a tempo, ao5 e ao12 (posizione di adesso). "
                                "Con 1 solo il PB. PB2, PB3… si segnalano quando ci sono abbastanza tempi "
                                "precedenti (almeno 4 per posizione: 12 per PB3), così una sessione nuova non "
                                "festeggia ogni solve."))

        f = self._section(v, "OBIETTIVI")
        f.addRow("Obiettivi", self._check("notify_goals", "Celebra gli obiettivi completati"))

        f = self._section(v, "DURATA")
        f.addRow("Durata delle notifiche", self._spin("notification_seconds", 2, 15, " s"))
        v.addStretch(1)
        return w

    # ================================================================== ASPETTO
    def _page_theme(self):
        w, v = self._page("Tema e colori", "Un tema predefinito come punto di partenza, poi ogni colore "
                                           "dell'interfaccia.")
        f = self._section(v, "TEMA")
        theme_row = QWidget()
        th = QHBoxLayout(theme_row)
        th.setContentsMargins(0, 0, 0, 0)
        tc = QComboBox()
        for k, t in THEMES.items():
            tc.addItem(t["label"], k)
        tc.setCurrentIndex(max(0, tc.findData(self.s["theme"])))
        tc.setMinimumWidth(200)
        apply_btn = QPushButton("Applica tema")
        apply_btn.setProperty("primary", True)
        apply_btn.clicked.connect(lambda: (self.s.apply_theme(tc.currentData()), self._rebuild()))
        th.addWidget(tc)
        th.addWidget(apply_btn)
        f.addRow("Tema predefinito", theme_row)
        f.addRow("", self._hint("Applicare un tema sostituisce tutti i colori, anche quelli dello sfondo e del "
                                "timer (pagine Sfondo e pannelli e Display del timer)."))
        for title, keys in THEME_COLOR_GROUPS:
            v.addSpacing(10)
            h = QLabel(title)
            h.setProperty("heading", True)
            v.addWidget(h)
            self._color_grid(v, keys)
        v.addStretch(1)
        return w

    def _page_background(self):
        w, v = self._page("Sfondo e pannelli", "Colore e bagliori dello sfondo, immagine e trasparenza dei "
                                               "pannelli.")
        f = self._section(v, "SFONDO")
        self._color_grid(v, BACKGROUND_COLOR_KEYS)
        f = self._form(v)
        f.addRow("Sfondo sfumato", self._check("bg_gradient", "Bagliori di colore sullo sfondo"))
        f.addRow("Intensità bagliori", self._slider("bg_glow", 0, 150))

        f = self._section(v, "IMMAGINE DI SFONDO")
        img_row = QWidget()
        ih = QHBoxLayout(img_row)
        ih.setContentsMargins(0, 0, 0, 0)
        self.img_label = QLabel(os.path.basename(self.s["bg_image"]) or "nessuna")
        pick = QPushButton("Scegli...")
        clear = QPushButton("Rimuovi")
        pick.clicked.connect(self._pick_image)
        clear.clicked.connect(lambda: (self.s.set("bg_image", ""), self.img_label.setText("nessuna")))
        ih.addWidget(self.img_label, 1)
        ih.addWidget(pick)
        ih.addWidget(clear)
        f.addRow("Immagine", img_row)
        f.addRow("Opacità immagine", self._slider("bg_image_opacity", 0, 100))
        f.addRow("Adattamento", self._combo("bg_image_mode", [
            ("cover", "Riempi (ritaglia)"), ("contain", "Adatta"), ("stretch", "Allunga"),
            ("tile", "Affianca"), ("center", "Centra")]))

        f = self._section(v, "PANNELLI")
        f.addRow("Opacità dei pannelli", self._slider("panel_opacity", 10, 100))
        f.addRow("Arrotondamento angoli", self._spin("corner_radius", 0, 28, " px"))
        v.addStretch(1)
        return w

    def _pick_image(self):
        path, _ = QFileDialog.getOpenFileName(self, "Immagine di sfondo", "",
                                              "Immagini (*.png *.jpg *.jpeg *.bmp *.gif *.webp)")
        if path:
            self.s.set("bg_image", path)
            self.img_label.setText(os.path.basename(path))

    def _page_display(self):
        w, v = self._page("Display del timer", "Font, dimensione, alone e colori del tempo grande.")
        f = self._section(v, "CIFRE")
        f.addRow("Font del timer", self._font_combo("timer_font_family"))
        f.addRow("Spessore", self._combo("timer_font_weight", [
            (300, "Sottile"), (400, "Normale"), (500, "Medio"), (600, "Semi-grassetto"), (700, "Grassetto"),
            (800, "Extra-grassetto")]))
        f.addRow("Stile", self._check("timer_seven_segment", "Display digitale a 7 segmenti"))
        f.addRow("Dimensione", self._slider("timer_size", 40, 160))
        f.addRow("Alone", self._check("timer_glow", "Alone colorato attorno al tempo (pronto, ispezione)"))

        v.addSpacing(10)
        h = QLabel("COLORI DEL TIMER")
        h.setProperty("heading", True)
        v.addWidget(h)
        self._color_grid(v, TIMER_COLOR_KEYS)
        v.addStretch(1)
        return w

    def _page_scale(self):
        w, v = self._page("Scala e testo", "Grandezza di tutta l'interfaccia e dei testi.")
        f = self._section(v, "SCALA DELL'INTERFACCIA")
        cb = QComboBox()
        scales = sorted(set(UI_SCALES) | {int(self.s["ui_scale"])})
        for pct in scales:
            cb.addItem(f"{pct}%" + ("  (predefinita)" if pct == 100 else ""), pct)
        cb.setCurrentIndex(max(0, cb.findData(int(self.s["ui_scale"]))))
        cb.setMinimumWidth(200)
        cb.currentIndexChanged.connect(lambda i: (self.s.set("ui_scale", cb.itemData(i)), self._scale_info()))
        f.addRow("Scala", cb)
        self.scale_info = QLabel()
        self.scale_info.setWordWrap(True)
        self.scale_info.setMinimumWidth(400)
        f.addRow("", self.scale_info)
        self.scale_restart = QPushButton("Riavvia ora per applicare")
        self.scale_restart.setProperty("primary", True)
        self.scale_restart.clicked.connect(self._restart)
        f.addRow("", self.scale_restart)
        f.addRow("", self._hint("Ingrandisce o riduce testi, pulsanti e grafici insieme. Si somma al "
                                "ridimensionamento di Windows, che cambia da un monitor all'altro: se l'app ti "
                                "sembra troppo grande o troppo piccola su uno schermo, regola qui. "
                                "La scala si applica al riavvio dell'app."))
        self._scale_info()

        f = self._section(v, "TESTO")
        f.addRow("Font dell'interfaccia", self._font_combo("ui_font_family"))
        f.addRow("Dimensione del testo", self._spin("ui_font_size", 8, 16, " pt"))
        f.addRow("Testo del dettaglio solve", self._spin("detail_font_size", 8, 18, " pt"))
        v.addStretch(1)
        return w

    def _scale_info(self):
        applied = self.main.applied_scale
        chosen = int(self.s["ui_scale"])
        dpr = self.main.screen().devicePixelRatio() if self.main.screen() else 1.0
        windows = round(dpr / (applied / 100) * 100)
        text = f"Questo monitor: Windows {windows}%  ·  csTimer Pro {applied}%"
        if chosen != applied:
            text += f"  →  {chosen}% dopo il riavvio"
        self.scale_info.setText(text)
        self.scale_restart.setVisible(chosen != applied)

    def _restart(self):
        self.accept()
        QTimer.singleShot(0, self.main.restart_app)

    # ================================================================== ALTRO
    def _page_data(self):
        w, v = self._page("Dati e backup", "Sessioni, tempi, penalità, scramble, commenti e impostazioni sono "
                                           "salvati automaticamente in locale.")
        f = self._section(v, "CARTELLA DEI DATI")
        path = QLabel(data_dir())
        path.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        f.addRow("Percorso", path)
        open_btn = QPushButton("Apri cartella")
        open_btn.clicked.connect(lambda: QDesktopServices.openUrl(QUrl.fromLocalFile(data_dir())))
        f.addRow("", open_btn)
        n_s = len(self.main.store.sessions)
        n_t = sum(len(s.solves) for s in self.main.store.sessions)
        f.addRow("Contenuto", QLabel(f"{n_s} sessioni, {n_t} tempi"))

        f = self._section(v, "BACKUP")
        exp = QPushButton("Esporta backup (JSON)...")
        imp = QPushButton("Ripristina da backup...")
        exp.clicked.connect(self._export)
        imp.clicked.connect(self._import_backup)
        f.addRow("Esporta", exp)
        f.addRow("Ripristina", imp)
        f.addRow("", self._hint("Il ripristino sostituisce tutte le sessioni attuali con quelle del backup."))

        f = self._section(v, "IMPORTA DA CSTIMER")
        cst = QPushButton("Importa da csTimer...")
        cst.clicked.connect(self._import_cstimer)
        f.addRow("csTimer", cst)
        f.addRow("", self._hint("Usa il file creato da csTimer con “Esporta su file”. Le sessioni vengono "
                                "aggiunte a quelle esistenti; quelle di eventi non supportati vengono saltate."))
        v.addStretch(1)
        return w

    def _export(self):
        path, _ = QFileDialog.getSaveFileName(self, "Esporta backup", "cstimerpro_backup.json", "JSON (*.json)")
        if not path:
            return
        try:
            self.main.store.export_file(path, self.s.values)
            QMessageBox.information(self, "Backup", "Backup esportato.")
        except OSError as e:
            QMessageBox.warning(self, "Backup", f"Errore: {e}")

    def _import_backup(self):
        path, _ = QFileDialog.getOpenFileName(self, "Ripristina backup", "", "JSON (*.json)")
        if not path:
            return
        try:
            data = Store.read_backup(path)
        except Exception as e:
            QMessageBox.warning(self, "Ripristino", f"File non valido: {e}")
            return
        n = sum(len(s.get("solves", [])) for s in data.get("sessions", []))
        ok = QMessageBox.question(
            self, "Ripristino", f"Sostituire tutte le sessioni attuali con le {len(data.get('sessions', []))} "
                                f"sessioni ({n} tempi) del backup?")
        if ok != QMessageBox.StandardButton.Yes:
            return
        try:
            self.main.store.export_file(os.path.join(data_dir(), "prima_del_ripristino.json"))
        except OSError:
            pass
        self.main.store.replace_with(data)
        if isinstance(data.get("settings"), dict):
            again = QMessageBox.question(self, "Ripristino", "Ripristinare anche le impostazioni salvate nel backup?")
            if again == QMessageBox.StandardButton.Yes:
                self.s.update_from(data["settings"])
                self._rebuild()
        self.main.reload_all()
        QMessageBox.information(self, "Ripristino", "Backup ripristinato.")

    def _import_cstimer(self):
        path, _ = QFileDialog.getOpenFileName(self, "Importa da csTimer", "", "File di csTimer (*.txt *.json);;Tutti (*)")
        if not path:
            return
        try:
            n_s, n_t, skipped = self.main.store.import_cstimer(path)
        except Exception as e:
            QMessageBox.warning(self, "Importazione", f"Impossibile leggere il file: {e}")
            return
        self.main.reload_all()
        msg = f"Importate {n_s} sessioni con {n_t} tempi."
        if skipped:
            msg += "\n\nSaltate (evento non supportato):\n- " + "\n- ".join(skipped)
        QMessageBox.information(self, "Importazione", msg)

    def _page_keys(self):
        w, v = self._page("Scorciatoie da tastiera")
        rows = [
            ("SPAZIO", "Tieni premuto e rilascia per partire; premi per fermare"),
            ("Qualsiasi tasto", "Ferma il timer (se impostato)"),
            ("Esc", "Annulla ispezione o preparazione; esce da una casella di testo"),
            ("Ctrl+1 / Ctrl+2 / Ctrl+3", "Solve mostrata: nessuna penalità / +2 / DNF"),
            ("Ctrl+Canc", "Elimina la solve mostrata"),
            ("Ctrl+Z / Ctrl+Y", "Rimette l'ultima solve eliminata / la elimina di nuovo"),
            ("Ctrl+F", "Cerca nella lista dei tempi (commento, tempi, date, dnf)"),
            ("Ctrl+→", "Nuovo scramble (Reroll)"),
            ("Ctrl+←", "Scramble precedente (Ultimo)"),
            ("← → ↑ ↓", "Porta davanti la faccia successiva dell'anteprima 3D (Anteprima e colori del puzzle)"),
            ("Ctrl+N", "Nuova sessione"),
            ("Ctrl+G", "Grafico della sessione"),
            ("Ctrl+P", "Profilo: record, andamento, confronti, attività"),
            ("Ctrl+D", "Riepilogo del giorno, della settimana, del mese"),
            ("Ctrl+,", "Impostazioni"),
            ("Alt+1 / Alt+2", "Timer (barra o Stackmat) / Manuale"),
            ("F11", "Grafico grande e Profilo: schermo intero"),
        ]
        g = QGridLayout()
        g.setHorizontalSpacing(24)
        g.setVerticalSpacing(10)
        for i, (k, d) in enumerate(rows):
            kl = QLabel(k)
            f = kl.font()
            f.setWeight(QFont.Weight.Bold)
            kl.setFont(f)
            g.addWidget(kl, i, 0)
            g.addWidget(QLabel(d), i, 1)
        g.setColumnStretch(1, 1)
        v.addSpacing(8)
        v.addLayout(g)
        v.addSpacing(8)
        v.addWidget(self._hint("La barra spaziatrice non avvia il timer quando stai scrivendo in una casella "
                               "di testo (es. il commento): clicca sul timer o premi Esc per tornare al timer."))
        v.addStretch(1)
        return w

    def _page_about(self):
        w, v = self._page(f"{APP_NAME} {APP_VERSION}", "Timer per speedcubing ispirato a csTimer.")
        text = (
            "<b>Scramble ufficiali (regolamento WCA, come TNoodle)</b><ul>"
            "<li><b>3x3, 3x3 One-Handed</b>: stato casuale uniforme risolto con l'algoritmo two-phase; "
            "scramble di al massimo 21 mosse.</li>"
            "<li><b>3x3 Blindfolded</b>: come il 3x3 più una delle 24 orientazioni casuali con mosse wide "
            "(Rw, Fw, Uw), reg. 4b3a.</li>"
            "<li><b>2x2</b>: stato casuale (almeno 4 mosse dal risolto), 11 mosse in U/R/F scelte con lo stesso "
            "criterio ergonomico di TNoodle.</li>"
            "<li><b>Pyraminx</b>: stato casuale (almeno 6 mosse), 11 mosse U/L/R/B più i tip.</li>"
            "<li><b>Skewb</b>: stato casuale (almeno 7 mosse), 11 mosse R/U/L/B in notazione WCA.</li>"
            "<li><b>Square-1</b>: stato casuale risolto in due fasi (forma e parità, poi permutazione) come "
            "TNoodle, nel formato (1,0) / (-3,3) / ...</li>"
            "<li><b>Clock</b>: le 14 mosse WCA con una quantità casuale ciascuna (lo stato è casuale).</li>"
            "<li><b>Megaminx</b>: 7 righe di mosse R++/D-- con U o U' alla fine (notazione di Pochmann, reg. 12d).</li>"
            "<li><b>4x4</b>: 40 mosse casuali in notazione WCA (R, Rw, U, Uw...): lo scramble ufficiale "
            "random-state richiede un risolutore a tre fasi troppo pesante per Python.</li>"
            "<li><b>Allenamento casi</b> (OLL, PLL, CLL): stato casuale del caso risolto dal two-phase o dalla "
            "tabella del 2x2.</li></ul>"
            "Gli scramble sono generati in un processo separato e ne viene tenuta pronta una scorta di 10 per "
            "evento.")
        lab = QLabel(text)
        lab.setWordWrap(True)
        lab.setTextFormat(Qt.TextFormat.RichText)
        v.addWidget(lab)
        v.addStretch(1)
        return w

    # ------------------------------------------------------------------ reset
    def _rebuild(self):
        self._sm_widgets = None
        c = self.s["colors"]
        QTimer.singleShot(0, lambda: (self.nav.set_icons(c["text_muted"], accent_text_color(c)),
                                      self._build_pages(self._current)))

    def _reset_section(self):
        key = self._current
        label = dict((k, t) for k, t, _i in PAGES)[key]
        if QMessageBox.question(self, "Ripristina", f"Ripristinare ai valori predefiniti la pagina "
                                                    f"“{label}”?") == QMessageBox.StandardButton.Yes:
            self.s.reset(key)
            self._rebuild()

    def _reset_all(self):
        if QMessageBox.question(self, "Ripristina tutto",
                                "Ripristinare TUTTE le impostazioni ai valori predefiniti?\n"
                                "Sessioni e tempi non vengono toccati.") == QMessageBox.StandardButton.Yes:
            self.s.reset(None)
            self._rebuild()
