"""Finestra delle impostazioni: pagine raggruppate per argomento, con ricerca."""

from __future__ import annotations

from cstimerpro.i18n import tr

import os
import unicodedata

from PyQt6.QtCore import QEvent, QSize, Qt, QTimer, QUrl, pyqtSignal
from PyQt6.QtGui import QDesktopServices, QFont, QIcon, QPainter
from PyQt6.QtWidgets import (QAbstractButton, QButtonGroup, QCheckBox, QComboBox, QDialog, QFileDialog,
                             QFontComboBox, QFormLayout, QGridLayout, QHBoxLayout, QLabel, QLineEdit,
                             QDoubleSpinBox, QProgressBar, QPushButton, QScrollArea,
                             QSizePolicy, QSlider,
                             QSpinBox, QStackedWidget, QVBoxLayout, QWidget)

from .. import APP_NAME, APP_VERSION
from ..backup import (MAX_IMAGE_BYTES, backup_counts, competition_count, oversized_images, pack_extras,
                      restore_files, restored_personal)
from ..model import Store
from ..paths import data_dir
from ..settings import (COLOR_LABELS, DEFAULT_AVERAGES, IMPROVEMENT_REFS, PB_RANK_LIMIT, PUZZLE_COLOR_LABELS,
                        SECTIONS, THEMES, TRAINING_PICKS, UI_SCALES, clean_averages)
from ..timefmt import format_ms
from .audio_input import STACKMAT_STATUS_COLORS, list_input_devices
from . import motion
from .dialogs import ask, confirm, message
from .icons import ui_icon
from .motion import SlidingIndicator
from .puzzle_view import PuzzleView
from .theme import accent_text_color
from .widgets import ColorButton, panel

# (gruppo, [(chiave, titolo, icona)]): ogni chiave ha il suo metodo _page_<chiave>
GROUPS = [
    (tr('CRONOMETRO'), [
        ("timer", tr('Timer e ispezione'), "stopwatch"),
        ("format", tr('Formato dei tempi'), "manual"),
        ("stackmat", "Stackmat", "stackmat"),
        ("modes", tr('Gara e Algorithm trainer'), "target"),
    ]),
    (tr('SCHERMATA PRINCIPALE'), [
        ("scramble", "Scramble", "reroll"),
        ("preview", tr('Anteprima e colori del puzzle'), "cube3d"),
        ("stats", tr('Statistiche e grafici'), "chart"),
        ("personal", tr('Il tuo spazio'), "dashboard"),
        ("notify", tr('Notifiche dei record'), "bell"),
    ]),
    (tr('ASPETTO'), [
        ("theme", tr('Tema e colori'), "palette"),
        ("background", tr('Sfondo e pannelli'), "image"),
        ("display", tr('Display del timer'), "stopwatch"),
        ("scale", tr('Scala e testo'), "zoom"),
    ]),
    (tr('ALTRO'), [
        ("language", tr("Lingua"), "info"),
        ("data", tr('Dati e backup'), "copy"),
        ("keys", tr('Scorciatoie'), "keyboard"),
        ("about", tr('Informazioni'), "info"),
    ]),
]
PAGES = [page for _group, pages in GROUPS for page in pages]
PAGE_KEYS = [p[0] for p in PAGES]
NARROW_BELOW = 960        # finestra più stretta: pagine scelte da un menu sopra la pagina
WRAP_BELOW = 620          # pagina più stretta: le etichette dei moduli vanno sopra i controlli
FIELD_TYPES = (QComboBox, QAbstractButton, QLineEdit, QSpinBox, QDoubleSpinBox, QSlider)

# colori dell'interfaccia divisi per pagina (quelli del timer e dello sfondo stanno altrove)
TIMER_COLOR_KEYS = ["timer_idle", "timer_hold", "timer_ready", "timer_running", "timer_inspect",
                    "timer_inspect_late"]
BACKGROUND_COLOR_KEYS = ["bg", "glow1", "glow2"]
THEME_COLOR_GROUPS = [
    (tr('PANNELLI E TESTO'), ["panel", "panel_border", "panel_alt", "text", "text_muted", "selection"]),
    (tr('ACCENTI E RECORD'), ["accent", "accent2", "pb"]),
    (tr('PULSANTI E CASELLE'), ["button", "button_hover", "button_text", "input_bg", "input_border", "input_text"]),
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
        self.indicator = SlidingIndicator(self, self.group)   # voce accesa che scorre

    def paintEvent(self, e):
        super().paintEvent(e)
        p = QPainter(self)
        self.indicator.paint(p)
        p.end()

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
        self.setWindowTitle(tr('Impostazioni'))
        self.resize(1000, 700)
        self.setMinimumSize(800, 540)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(16, 16, 16, 12)
        lay.setSpacing(10)
        # finestra stretta: ricerca e menu delle pagine sopra la pagina, che prende tutta la larghezza
        self.top_bar = QWidget()
        self.top_row = QHBoxLayout(self.top_bar)
        self.top_row.setContentsMargins(0, 0, 0, 0)
        self.top_row.setSpacing(8)
        self.nav_combo = QComboBox()
        self.nav_combo.setMinimumWidth(220)
        self.nav_combo.setToolTip(tr('Pagina delle impostazioni'))
        self.nav_combo.activated.connect(lambda i: self._page_changed(self.nav_combo.itemData(i)))
        self.top_row.addWidget(self.nav_combo)
        self.top_bar.hide()
        lay.addWidget(self.top_bar)
        body = QHBoxLayout()
        body.setSpacing(14)
        side = QVBoxLayout()
        side.setSpacing(8)
        self.search = QLineEdit()
        self.search.setPlaceholderText(tr("Cerca un'impostazione…"))
        self.search.setClearButtonEnabled(True)
        self.search.addAction(ui_icon("search", self.s.color("text_muted")), QLineEdit.ActionPosition.LeadingPosition)
        self.search.setToolTip(tr('Cerca tra le voci di tutte le pagine (es. “scala”, “ispezione”, “ao50”): porta alla voce trovata; Invio passa alla successiva'))
        self.search.installEventFilter(self)
        self._side = side
        side.addWidget(self.search)
        self.nav = NavList()
        nav_scroll = QScrollArea()
        nav_scroll.setWidgetResizable(True)
        nav_scroll.setFrameShape(QScrollArea.Shape.NoFrame)
        nav_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        nav_scroll.setWidget(self.nav)
        side.addWidget(nav_scroll, 1)
        self.no_results = QLabel(tr('Nessuna impostazione trovata'))
        self.no_results.setProperty("hint", True)
        self.no_results.setWordWrap(True)
        self.no_results.hide()
        side.addWidget(self.no_results)
        side_host = self.side_host = QWidget()
        side_host.setLayout(side)
        side_host.setFixedWidth(250)
        self.stack = QStackedWidget()
        body.addWidget(side_host)
        body.addWidget(self.stack, 1)
        lay.addLayout(body, 1)
        bottom = QHBoxLayout()
        self.btn_reset_section = QPushButton(tr('Ripristina questa pagina'))
        self.btn_reset_all = QPushButton(tr('Ripristina tutto ai valori predefiniti'))
        self.btn_reset_all.setProperty("danger", True)
        close = QPushButton(tr('Chiudi'))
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
        # colonna delle pagine larga quanto la voce più lunga (niente nomi tagliati)
        widest = max(b.sizeHint().width() for b in self.nav.buttons.values()) + 34
        side_host.setFixedWidth(min(300, max(250, widest)))
        c = self.s["colors"]
        self.nav.set_icons(c["text_muted"], accent_text_color(c))
        self.nav.selected.connect(self._page_changed)
        self.search.textChanged.connect(self._filter)
        self._sm_widgets = None
        self._search_cache: dict[str, str] = {}
        self._current = PAGE_KEYS[0]
        self._narrow = None
        self._hits: list[tuple[str, QWidget]] = []      # voci trovate dalla ricerca (pagina, controllo)
        self._hit = -1
        self._marked: list[QWidget] = []
        self._fill_nav_combo(None)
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
            sc.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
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
        self._wrap_forms(key)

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

    def _wrap_forms(self, key: str):
        """Pagina stretta: ogni etichetta sopra il suo controllo, così niente esce dal bordo."""
        sc = self.stack.widget(PAGE_KEYS.index(key))
        width = sc.viewport().width() if sc.isVisible() else self.stack.width()
        policy = (QFormLayout.RowWrapPolicy.WrapAllRows if width < WRAP_BELOW
                  else QFormLayout.RowWrapPolicy.DontWrapRows)
        for form in sc.widget().findChildren(QFormLayout):
            if form.rowWrapPolicy() != policy:
                form.setRowWrapPolicy(policy)

    def resizeEvent(self, e):
        super().resizeEvent(e)
        if not hasattr(self, "_built_pages"):
            return
        self._layout_for_width()
        if self._current in self._built_pages:
            self._wrap_forms(self._current)

    def _layout_for_width(self):
        """Larga: ricerca e pagine in colonna a sinistra. Stretta: ricerca e menu delle pagine
        in una riga sopra, la pagina su tutta la larghezza."""
        narrow = self.width() < NARROW_BELOW
        if narrow == self._narrow:
            return
        self._narrow = narrow
        if narrow:
            self._side.removeWidget(self.search)
            self.top_row.insertWidget(0, self.search, 1)
        else:
            self.top_row.removeWidget(self.search)
            self._side.insertWidget(0, self.search)
        self.side_host.setVisible(not narrow)
        self.top_bar.setVisible(narrow)
        self.search.show()

    def _fill_nav_combo(self, keys: set[str] | None):
        """Menu delle pagine (finestra stretta): gruppi come voci non selezionabili."""
        combo = self.nav_combo
        combo.blockSignals(True)
        combo.clear()
        c = self.s["colors"]
        for group, pages in GROUPS:
            shown = [p for p in pages if keys is None or p[0] in keys]
            if not shown:
                continue
            combo.addItem(group)
            combo.model().item(combo.count() - 1).setEnabled(False)
            for key, label, icon in shown:
                combo.addItem(ui_icon(icon, c["text_muted"]), label, key)
        combo.setCurrentIndex(max(0, combo.findData(self._current)))
        combo.blockSignals(False)

    def _page_changed(self, key: str):
        if key not in PAGE_KEYS:
            return
        moved = key != self._current or self.stack.currentIndex() != PAGE_KEYS.index(key)
        self._current = key
        self._ensure_built(key)
        self.stack.setCurrentIndex(PAGE_KEYS.index(key))
        if moved:
            motion.switch_page(self.stack.currentWidget(), dy=10)
        self.nav.set_current(key)
        i = self.nav_combo.findData(key)
        if i >= 0:
            self.nav_combo.setCurrentIndex(i)
        self._wrap_forms(key)
        self.btn_reset_section.setEnabled(key in SECTIONS)
        # scelta un'altra pagina durante la ricerca: la sua prima voce trovata
        if self._hits and (self._hit < 0 or self._hits[self._hit][0] != key):
            first = next((i for i, (k, _w) in enumerate(self._hits) if k == key), None)
            if first is not None:
                self._show_hit(first)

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
        self._clear_marks()
        self._hits, self._hit = [], -1
        if not words:
            self.nav.set_visible_keys(None)
            self._fill_nav_combo(None)
            self.no_results.hide()
            return
        found = {k for k in PAGE_KEYS if all(w in self._search_text(k) for w in words)}
        self.nav.set_visible_keys(found)
        self._fill_nav_combo(found)
        self.no_results.setVisible(not found)
        self.no_results.setText(tr('Nessuna impostazione trovata'))
        self._hits = [hit for k in PAGE_KEYS if k in found for hit in self._page_hits(k, words)]
        if self._hits:
            # la prima voce della pagina aperta, se ne ha; altrimenti la prima in assoluto
            here = next((i for i, (k, _w) in enumerate(self._hits) if k == self._current), 0)
            self._show_hit(here)
        elif found and self._current not in found:
            self._page_changed(self.nav.visible_keys()[0])

    @staticmethod
    def _texts(w: QWidget) -> str:
        if isinstance(w, QComboBox) and not isinstance(w, QFontComboBox):
            return " ".join(w.itemText(i) for i in range(w.count()))
        if isinstance(w, (QLabel, QAbstractButton)):
            return w.text()
        return ""

    def _page_hits(self, key: str, words: list[str]) -> list[tuple[str, QWidget]]:
        """Voci della pagina che contengono le parole, dall'alto in basso: le righe dei moduli
        (etichetta e controllo insieme) e i testi e i controlli fuori dai moduli."""
        page = self.stack.widget(PAGE_KEYS.index(key)).widget()
        row_of = {}                                   # widget -> riga del modulo (etichetta, controllo)
        for form in page.findChildren(QFormLayout):
            for r in range(form.rowCount()):
                label = form.itemAt(r, QFormLayout.ItemRole.LabelRole)
                field = form.itemAt(r, QFormLayout.ItemRole.FieldRole) or                     form.itemAt(r, QFormLayout.ItemRole.SpanningRole)
                fw = field.widget() if field is not None else None
                if fw is None:
                    continue
                lw = label.widget() if label is not None else None
                row = (lw, fw)
                for x in [fw] + fw.findChildren(QWidget) + ([lw] if lw is not None else []):
                    row_of[x] = row
        rows, done = [], set()
        # i figli escono nell'ordine in cui sono stati creati, cioè dall'alto in basso
        for w in page.findChildren(QWidget):
            row = row_of.get(w)
            if row is not None:
                if row in done:
                    continue
                done.add(row)
                lw, fw = row
                members = [fw] + fw.findChildren(QWidget) + ([lw] if lw is not None else [])
                text = " ".join(self._texts(x) for x in members)
                target = lw if isinstance(fw, QLabel) and lw is not None and lw.text() else fw
                rows.append((target, text))
            elif isinstance(w, (QLabel,) + FIELD_TYPES):
                rows.append((w, self._texts(w)))
        found = [w for w, t in rows if all(x in _norm(t) for x in words)]
        if not found and rows:       # parole sparse tra più voci: quella che ne contiene di più
            score, first = max(((sum(x in _norm(t) for x in words), -i) for i, (_w, t) in enumerate(rows)))
            found = [rows[-first][0]] if score else []
        return [(key, w) for w in found]

    def _clear_marks(self):
        for w in self._marked:
            try:
                w.setProperty("found", False)
                w.style().unpolish(w)
                w.style().polish(w)
            except RuntimeError:            # pagina ricostruita: il controllo non c'è più
                pass
        self._marked = []

    def _show_hit(self, i: int):
        """Apre la pagina della voce `i`, la porta in vista e la evidenzia (con la sua etichetta)."""
        self._clear_marks()
        self._hit = i
        key, w = self._hits[i]
        if key != self._current:
            hits, self._hits = self._hits, []           # niente ricorsione in _page_changed
            self._page_changed(key)
            self._hits = hits
        marks = [w]
        form = next((f for f in w.parentWidget().findChildren(QFormLayout) if f.indexOf(w) >= 0), None) \
            if w.parentWidget() is not None else None
        if form is not None:
            row, _role = form.getWidgetPosition(w)
            label = form.itemAt(row, QFormLayout.ItemRole.LabelRole)
            if label is not None and label.widget() is not None and label.widget() is not w:
                marks.append(label.widget())
        for m in marks:
            m.setProperty("found", True)
            m.style().unpolish(m)
            m.style().polish(m)
        self._marked = marks
        sc = self.stack.widget(PAGE_KEYS.index(key))
        sc.ensureWidgetVisible(w, 0, 80)
        n = len(self._hits)
        self.no_results.setText(tr('{0} di {1} · Invio: la successiva', f'{i + 1}', f'{n}') if n > 1 else "")
        self.no_results.setVisible(n > 1)

    def eventFilter(self, obj, event):
        # Invio nella ricerca: la voce successiva (non chiude la finestra)
        if obj is self.search and event.type() == QEvent.Type.KeyPress \
                and event.key() in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
            if self._hits:
                self._show_hit((self._hit + 1) % len(self._hits))
            return True
        return super().eventFilter(obj, event)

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
        h.setMinimumWidth(280)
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

    def _kinds_row(self, key: str = "notify_kinds") -> QWidget:
        """Una casella per singolo, mo3 e ogni media della tabella (più quelle già scelte)."""
        chosen = list(self.s[key])
        kinds = ["single", "mo3"] + [f"ao{n}" for n in self.s["stats_averages"]]
        kinds += [k for k in chosen if k not in kinds]
        row = QWidget()
        grid = QGridLayout(row)
        grid.setContentsMargins(0, 0, 0, 0)
        grid.setHorizontalSpacing(18)
        grid.setVerticalSpacing(6)
        boxes = {}

        def changed():
            self.s.set(key, [k for k, b in boxes.items() if b.isChecked()])

        for i, kind in enumerate(kinds):
            b = QCheckBox(tr('singolo') if kind == "single" else kind)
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
        w, v = self._page(tr('Timer e ispezione'), tr('Come parte e come si ferma il timer, e cosa mostra mentre risolvi.'))
        f = self._section(v, tr('AVVIO E STOP'))
        f.addRow(tr('Inserimento tempi'), self._combo("input_method", [
            ("space", tr('Timer (barra spaziatrice o Stackmat)')), ("manual", tr('Manuale (digitando il tempo)'))]))
        f.addRow("", self._hint(tr("Con “Timer” si usa la barra spaziatrice; se colleghi uno Stackmat al microfono l'app se ne accorge e prende i tempi da lì (pagina Stackmat).")))
        f.addRow(tr('Tenere premuta la barra per'), self._combo("hold_time", [
            (0.0, tr('0 s (parte al rilascio)')), (0.3, tr('0,3 s (come csTimer)')), (0.55, "0,55 s"), (1.0, "1 s")]))
        f.addRow(tr('Fermare il timer con'), self._combo("stop_key", [
            ("any", tr('Qualsiasi tasto')), ("space", tr('Solo la barra spaziatrice'))]))

        f = self._section(v, tr('ISPEZIONE WCA'))
        f.addRow(tr('Ispezione'), self._check("inspection", tr('15 secondi di ispezione (+2 oltre 15 s, DNF oltre 17 s)')))
        f.addRow("", self._hint(tr("L'ispezione non si applica mai al 3x3 Blindfolded. Con l'inserimento manuale SPAZIO avvia i 15 secondi e SPAZIO di nuovo segna la partenza: la penalità dell'ispezione si aggiunge al tempo che scrivi.")))
        f.addRow(tr('Avviso a 8 s e 12 s'), self._combo("inspection_alert", [
            ("none", tr('Nessuno')), ("visual", tr('Solo a schermo')), ("beep", tr('Suono')), ("voice", tr('Voce'))]))

        f = self._section(v, tr('DURANTE LA SOLVE'))
        f.addRow(tr('Al posto del tempo mostra'), self._combo("timer_update", [
            ("realtime", tr('Il tempo che scorre')), ("0.1", tr('Il tempo, solo ai decimi')),
            ("seconds", tr('Il tempo, solo i secondi')), ("solve", tr('La scritta “solve” (tempo nascosto)')),
            ("none", tr('Niente'))]))
        f.addRow("", self._hint(tr('Il tempo compare comunque appena fermi il timer. Nasconderlo aiuta a non distrarsi durante la solve.')))
        f.addRow(tr('Schermata'), self._check("hide_while_timing", tr('Nascondi tutto tranne il timer')))
        v.addStretch(1)
        return w

    def _page_format(self):
        w, v = self._page(tr('Formato dei tempi'), tr('Come vengono scritti i tempi e come si inseriscono a mano.'))
        f = self._section(v, tr('VISUALIZZAZIONE'))
        f.addRow(tr('Precisione'), self._check("millis", tr('Usa i millesimi (0.001) invece dei centesimi')))
        f.addRow(tr('Separatore decimale'), self._combo("decimal_sep", [(".", tr('Punto (12.34)')), (",", tr('Virgola (12,34)'))]))
        f.addRow(tr('Percentuali'), self._check("pct_decimals", tr('Con due decimali (83,33%)')))
        f.addRow("", self._hint(tr('Senza, le percentuali non hanno decimali (83%): statistiche del grafico, Profilo, Riepilogo e “Rispetto al solito”.')))

        f = self._section(v, tr('INSERIMENTO MANUALE'))
        f.addRow(tr('Numero senza separatore'), self._combo("int_unit", [
            ("cs", tr('Ultime due cifre = centesimi (1234 = 12.34)')),
            ("s", tr('Secondi (12 = 12.00)')), ("ms", tr('Millisecondi (12340 = 12.34)'))]))
        f.addRow("", self._hint(tr('Sono accettati sempre sia il punto sia la virgola. Con il “+” finale il tempo scritto comprende già il +2: 16.48+ vale 16.48 con 14.48 sul timer. “dnf” registra un DNF.')))
        f.addRow("", self._hint(tr("Una solve eliminata si rimette con “Annulla” nell'avviso o con Ctrl+Z (Ctrl+Y la elimina di nuovo).")))
        v.addStretch(1)
        return w

    def _page_modes(self):
        w, v = self._page(tr('Gara e Algorithm trainer'), tr('Apri Gara o Algorithm trainer con i pulsanti nella schermata principale.'))
        f = self._section(v, "ALGORITHM TRAINER")
        f.addRow(tr('Prossimo caso'), self._combo("training_pick", list(TRAINING_PICKS.items())))
        from ..orientation import COLORS, fronts
        top = QComboBox()
        front = QComboBox()
        for key, label in COLORS.items():
            top.addItem(label, key)
        top.setCurrentIndex(top.findData(self.s["training_top"]))

        def fill_front():
            front.blockSignals(True)
            front.clear()
            for key in fronts(top.currentData()):
                front.addItem(COLORS[key], key)
            i = front.findData(self.s["training_front"])
            front.setCurrentIndex(max(0, i))
            front.blockSignals(False)

        def orient():
            allowed = fronts(top.currentData())
            chosen = self.s["training_front"]
            self.s.update_from({"training_top": top.currentData(),
                                "training_front": chosen if chosen in allowed else allowed[0]})
            fill_front()

        fill_front()
        top.currentIndexChanged.connect(orient)
        front.currentIndexChanged.connect(lambda: self.s.set("training_front", front.currentData()))
        f.addRow(tr('Colore sopra'), top)
        f.addRow(tr('Colore davanti'), front)
        f.addRow("", self._hint(tr('La faccia risolta o F2L rimane sotto. Scegli due colori adiacenti; anteprima e disegni dei casi seguono questo orientamento.')))
        f.addRow("", self._hint(tr('OLL, PLL, COLL, ZBLS e ZBLL per 3x3 e 3x3 One-Handed; CLL ed EG (EG-0, EG-1 ed EG-2, con i PBL) per il 2x2. Gli scramble sono random-state; il nome del caso compare a timer fermo. Le solve di allenamento non contano per record, notifiche e Profilo (contano per la streak).')))
        f = self._section(v, tr('GARA'))
        f.addRow("", self._hint(tr("Media di 5 con ispezione obbligatoria (migliore di 3 per il 3BLD), cutoff e tempo limite come nelle gare WCA, conferma di ogni tentativo e 2 scramble di riserva (anche con l'inserimento manuale l'ispezione si fa con l'app). Le gare non entrano nelle sessioni: finiscono nello storico.")))
        history = QPushButton(tr('Storico delle gare...'))
        history.clicked.connect(self.main.open_history)
        f.addRow("", history)
        v.addStretch(1)
        return w

    def _page_stackmat(self):
        w, v = self._page("Stackmat", tr("Timer per speedcubing collegato con un cavo jack 3,5 mm all'ingresso microfono (SpeedStacks Gen2-Gen5, QiYi Speedcube Timer e compatibili)."))
        f = self._section(v, tr('RILEVAMENTO'))
        f.addRow(tr('Automatico'), self._check("stackmat_auto", tr('Ascolta il microfono e usa lo Stackmat appena è collegato')))
        f.addRow("", self._hint(tr("Funziona con il metodo “Timer”: senza Stackmat resta la barra spaziatrice. Il microfono resta in ascolto (Windows mostra l'icona del microfono in uso); togli la spunta se non usi uno Stackmat.")))
        f = self._section(v, tr('COLLEGAMENTO'))
        dev_row = QWidget()
        dh = QHBoxLayout(dev_row)
        dh.setContentsMargins(0, 0, 0, 0)
        self.dev_combo = QComboBox()
        self.dev_combo.setMinimumWidth(300)
        refresh = QPushButton(tr('Aggiorna'))
        dh.addWidget(self.dev_combo)
        dh.addWidget(refresh)
        self._fill_devices()
        self.dev_combo.currentIndexChanged.connect(
            lambda i: self.s.set("stackmat_device", self.dev_combo.itemData(i) or ""))
        refresh.clicked.connect(self._fill_devices)
        f.addRow(tr('Dispositivo di ingresso'), dev_row)
        f.addRow(tr('Protocollo'), self._combo("stackmat_protocol", [
            ("stackmat", "Stackmat (SpeedStacks, QiYi, YJ...)"), ("moyu", "MoYu timer")]))
        f.addRow(tr('Canale audio'), self._combo("stackmat_channel", [(0, tr('Sinistro / mono')), (1, tr('Destro'))]))
        f.addRow(tr('Stato del timer'), self._check("stackmat_use_header",
                                                tr('Usa le informazioni di stato inviate dal timer (consigliato)')))
        # stato della connessione
        f = self._section(v, tr('STATO'))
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
        g.addWidget(QLabel(tr('Tempo letto')), 1, 1)
        g.addWidget(self.sm_time, 2, 1)
        g.addWidget(QLabel(tr('Livello del segnale')), 3, 1)
        g.addWidget(self.sm_level, 4, 1)
        f.addRow(tr('Connessione'), box)
        self.sm_activate = QPushButton(tr('Attiva il rilevamento dello Stackmat'))
        self.sm_activate.clicked.connect(lambda: (self.s.set("input_method", "space"),
                                                  self.s.set("stackmat_auto", True)))
        f.addRow("", self.sm_activate)
        self._sm_widgets = True
        self.stackmat_status(*self.main.stackmat_status)
        v.addSpacing(8)
        v.addWidget(self._hint(
            tr("Suggerimenti: usa un cavo jack 3,5 mm (TRS) dalla porta dati del timer all'ingresso microfono; sui portatili con presa combinata cuffie/microfono serve un adattatore o una scheda audio USB. In Windows disattiva i miglioramenti audio e la soppressione del rumore del microfono e consenti alle app desktop di usare il microfono (Impostazioni > Privacy > Microfono). Il tempo viene registrato quando il timer si ferma; con l'ispezione attiva, appoggiare una mano sul timer azzerato (o premere SPAZIO) avvia i 15 secondi.")))
        v.addStretch(1)
        return w

    def _fill_devices(self):
        cur = self.s["stackmat_device"]
        self.dev_combo.blockSignals(True)
        self.dev_combo.clear()
        self.dev_combo.addItem(tr('Predefinito di sistema'), "")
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
            heads = {" ": tr('in corsa'), "S": tr('fermo'), "I": tr('azzerato'), "A": tr('pronto'), "L": tr('mano sinistra'),
                     "R": tr('mano destra'), "C": tr('due mani')}
            t = format_ms(st.time_ms, st.unit == 1, self.s["decimal_sep"])
            self.sm_time.setText(f"{t}   ({heads.get(st.head, st.head)})")
        except RuntimeError:
            pass

    # ================================================================== SCHERMATA PRINCIPALE
    def _page_scramble(self):
        w, v = self._page("Scramble", tr('Aspetto dello scramble sopra al timer.'))
        f = self._section(v, tr('TESTO'))
        f.addRow("Font", self._font_combo("scramble_font_family"))
        f.addRow(tr('Grassetto'), self._check("scramble_bold", tr('Scramble in grassetto')))
        f.addRow(tr('Dimensione massima'), self._spin("scramble_font_max", 8, 60, " pt"))
        f.addRow(tr('Dimensione minima'), self._spin("scramble_font_min", 6, 40, " pt"))
        f.addRow("", self._hint(tr("Lo scramble resta su una riga riducendo il font fino alla dimensione minima; va a capo solo se non c'è altro modo.")))
        f.addRow(tr('Allineamento'), self._combo("scramble_align", [
            ("left", tr('A sinistra')), ("center", tr('Centrato')), ("right", tr('A destra'))]))
        f = self._section(v, tr('INTERAZIONE'))
        f.addRow(tr('Clic sullo scramble'), self._combo("scramble_click", [
            ("none", tr('Nessuna azione')), ("copy", tr('Copia negli appunti')), ("next", tr('Nuovo scramble'))]))
        f.addRow("", self._hint(tr('Con il tasto destro sullo scramble puoi sempre copiarlo o cambiarlo.')))
        v.addStretch(1)
        return w

    def _page_preview(self):
        w, v = self._page(tr('Anteprima e colori del puzzle'),
                          tr('Il puzzle scramblato accanto al tempo, prima di partire.'))
        f = self._section(v, tr('ANTEPRIMA'))
        f.addRow(tr('Anteprima'), self._check("preview_show", tr('Mostra il puzzle scramblato accanto al tempo')))
        f.addRow(tr('Vista predefinita'), self._combo("preview_mode", [("3d", tr('3D ruotabile')), ("2d", "Net 2D")]))
        f.addRow(tr('Dimensione'), self._slider("preview_size", 60, 150))
        f.addRow(tr('Rotazione 3D'), self._check("preview_spin", tr('Ruota lentamente a riposo')))
        f.addRow(tr('Dopo ogni solve'), self._check("preview_reset_after_solve",
                                                tr('Torna alla vista iniziale (verde davanti, bianco sopra)')))
        f.addRow(tr('Velocità di rotazione'), self._spin("preview_spin_speed", 1, 30, " °/s"))

        f = self._section(v, tr('FRECCE DIREZIONALI'))
        f.addRow(tr('Frecce ← → ↑ ↓'), self._check("preview_arrows", tr("Portano davanti la faccia successiva dell'anteprima 3D")))
        f.addRow(tr("Durata dell'animazione"), self._spin("preview_arrow_ms", 0, 2000, " ms"))
        pause = QDoubleSpinBox()
        pause.setRange(0.0, 60.0)
        pause.setSingleStep(0.5)
        pause.setDecimals(1)
        pause.setSuffix(" s")
        pause.setValue(float(self.s["preview_arrow_pause"]))
        pause.setMinimumWidth(110)
        pause.valueChanged.connect(lambda val: self.s.set("preview_arrow_pause", float(val)))
        f.addRow(tr('Pausa della rotazione'), pause)
        f.addRow("", self._hint(tr("Ogni freccia porta la faccia successiva in quella direzione perfettamente davanti e dritta, con il giro più corto (più o meno di 90° secondo come è girato il puzzle) e un'animazione che rallenta alla fine. Con → arriva la faccia di destra, con ← quella di sinistra, con ↑ quella di sopra e con ↓ quella di sotto. Dopo una freccia la rotazione automatica resta ferma per il tempo indicato (0 = riparte subito). Le frecce non fanno nulla mentre scrivi in una casella di testo.")))

        v.addSpacing(10)
        h = QLabel(tr('COLORI DEI PUZZLE'))
        h.setProperty("heading", True)
        v.addWidget(h)
        v.addWidget(self._hint(tr('Schema WCA: bianco sopra e verde davanti per cubi e Skewb; Pyraminx con giallo sotto e verde davanti; Megaminx come TNoodle. Lo Square-1 usa i colori del cubo con il giallo sopra e il rosso davanti, come le immagini ufficiali.')))
        prev_row = QHBoxLayout()
        self._previews = []
        for kind, label in (("cube3", tr('Cubo')), ("skewb", "Skewb"), ("pyraminx", "Pyraminx"),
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
        w, v = self._page(tr('Statistiche e grafici'), tr('Lista dei tempi, tabella delle medie e grafici della colonna sinistra.'))
        f = self._section(v, tr('SESSIONI'))
        f.addRow(tr('Filtro evento'), self._check("sessions_filter_event", tr("Mostra solo le sessioni dell'evento selezionato")))
        f.addRow("", self._hint(tr("Per default sono disponibili tutte le sessioni. Scegliendone una, l'evento e il tipo di allenamento cambiano automaticamente.")))
        f = self._section(v, tr('LISTA DEI TEMPI'))
        f.addRow(tr('Ordine'), self._check("list_newest_first", tr('Tempi più recenti in alto')))
        f.addRow(tr('Record personali'), self._check("highlight_pb", tr('Evidenzia i PB nella lista')))

        f = self._section(v, tr('TABELLA DELLE STATISTICHE'))
        f.addRow(tr('Riepilogo'), self._check("show_summary", tr('Mostra numero di solve e media della sessione')))
        avg_row = QWidget()
        ah = QHBoxLayout(avg_row)
        ah.setContentsMargins(0, 0, 0, 0)
        self.avg_edit = QLineEdit(", ".join(str(n) for n in self.s["stats_averages"]))
        self.avg_edit.setMinimumWidth(260)
        self.avg_edit.setToolTip(tr('Numeri di solve delle medie aoN, separati da virgole (da 3 in su)'))
        self.avg_edit.editingFinished.connect(self._averages_edited)
        default = QPushButton(tr('Predefinite'))
        default.setToolTip(", ".join(f"ao{n}" for n in DEFAULT_AVERAGES))
        default.clicked.connect(lambda: self._set_averages(list(DEFAULT_AVERAGES)))
        ah.addWidget(self.avg_edit)
        ah.addWidget(default)
        f.addRow(tr('Medie aoN mostrate'), avg_row)
        f.addRow("", self._hint(tr('Singolo e mo3 (media semplice di 3) ci sono sempre. Nella tabella puoi aggiungere una media con il + in alto a destra e toglierla con la × che compare passandoci sopra.')))
        f.addRow("", self._hint(
            tr('Esclusioni: fino ad ao12 si tolgono il tempo migliore e il peggiore; oltre, il 5% più veloce e il 5% più lento (ao25: 2, ao50: 3, ao100: 5, ao1000: 50). Un DNF conta come il tempo peggiore: se i DNF sono più degli esclusi la media è DNF. In mo3 basta un DNF.')))

        f = self._section(v, tr('GRAFICI'))
        f.addRow(tr('Grafico piccolo'), self._check("chart_show", tr("Mostra il grafico dell'andamento sotto la lista dei tempi")))
        f.addRow(tr('Linea di tendenza'), self._check("chart_trend", tr("Mostra la retta di tendenza nei grafici della sessione e dell'andamento")))
        f.addRow(tr('Grafico grande e Profilo'), self._combo("large_view_mode", [
            ("embedded", tr('Nella finestra principale')),
            ("window", tr('In finestre separate'))]))
        f.addRow("", self._hint(tr('Le finestre separate si aprono ingrandite, con la normale barra del titolo; F11 passa allo schermo intero. La scelta vale dalla prossima apertura.')))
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
        w, v = self._page(tr('Il tuo spazio'), tr('I riquadri in basso a destra: streak, confronto con il solito, attività e obiettivi.'))
        f = self._section(v, tr('RIQUADRI'))
        f.addRow(tr('Spazio personale'), self._check("dashboard_show", tr('Mostra i riquadri')))
        b = QPushButton(tr('Scegli e riordina i riquadri…'))
        b.clicked.connect(self.main.dashboard.customize)
        f.addRow("", b)

        f = self._section(v, tr('RISPETTO AL SOLITO'))
        f.addRow(tr('Confronta la media di oggi con'), self._combo("improvement_ref", [
            (k, tr('Il giorno precedente con solve') if k == "prev_day" else label[0].upper() + label[1:])
            for k, (label, _text) in IMPROVEMENT_REFS.items()]))
        f.addRow("", self._hint(tr("Media dei tempi validi (DNF esclusi) dell'evento corrente, di tutte le sessioni. Il riquadro scrive sempre con cosa sta confrontando; si può cambiare anche con il clic destro sul riquadro.")))

        f = self._section(v, "STREAK")
        f.addRow(tr('Animazione'), self._check("streak_animation", tr('Anima la fiammella')))

        f = self._section(v, tr('PROFILO'))
        b = QPushButton(tr('Modifica profilo e obiettivi…'))
        b.clicked.connect(lambda: self.main.dashboard.open_personal())
        f.addRow(tr('Profilo e obiettivi'), b)
        v.addStretch(1)
        return w

    def _page_notify(self):
        w, v = self._page(tr('Notifiche dei record'), tr('Il messaggio che compare in alto quando batti un record.'))
        f = self._section(v, tr('DOPO UNA SOLVE'))
        f.addRow(tr('Notifiche'), self._check("notify_records", tr('Mostra una notifica quando batti un record')))
        f.addRow(tr('Record da segnalare'), self._kinds_row())
        f.addRow(tr('Periodi'), self._checks_row([("notify_ever", tr('Di sempre (PB)')), ("notify_day", tr('Del giorno')),
                                              ("notify_week", tr('Della settimana')), ("notify_month", tr('Del mese'))]))
        f.addRow("", self._hint(tr('Esempi: “Nuovo PB ao5!” quando batti il record di sempre, “Miglior ao12 della settimana!” quando è la migliore da lunedì. Il primo valore di un periodo e i pareggi non contano. Un clic sul riquadro della notifica permette di togliere subito una media.')))
        f.addRow(tr('Ambito'), self._check("notify_session_only", tr('Solo i record della sessione corrente')))
        f.addRow(tr('Classifica dei PB'), self._spin("pb_rank_max", 1, PB_RANK_LIMIT))
        f.addRow(tr('PB2, PB3… per'), self._kinds_row("notify_rank_kinds"))
        f.addRow("", self._hint(tr('Per le medie non spuntate si segnala solo il PB: su una ao100 la terza migliore di sempre conta poco.')))
        f.addRow("", self._hint(tr("Fino a che posizione segnalare i record di sempre: con 5 una solve che diventa la terza migliore di sempre fa comparire “PB3 singolo!”, e nella lista dei tempi l'etichetta PB, PB2… PB5 accanto a tempo, ao5 e ao12 (posizione di adesso). Con 1 solo il PB. PB2, PB3… si segnalano quando ci sono abbastanza tempi precedenti (almeno 4 per posizione: 12 per PB3), così una sessione nuova non festeggia ogni solve.")))

        f = self._section(v, tr('OBIETTIVI'))
        f.addRow(tr('Obiettivi'), self._check("notify_goals", tr('Celebra gli obiettivi completati')))

        f = self._section(v, tr('DURATA'))
        f.addRow(tr('Durata delle notifiche'), self._spin("notification_seconds", 2, 15, " s"))
        v.addStretch(1)
        return w

    # ================================================================== ASPETTO
    def _page_theme(self):
        w, v = self._page(tr('Tema e colori'), tr("Un tema predefinito come punto di partenza, poi ogni colore dell'interfaccia."))
        f = self._section(v, tr('TEMA'))
        theme_row = QWidget()
        th = QHBoxLayout(theme_row)
        th.setContentsMargins(0, 0, 0, 0)
        tc = QComboBox()
        for k, t in THEMES.items():
            tc.addItem(t["label"], k)
        tc.setCurrentIndex(max(0, tc.findData(self.s["theme"])))
        tc.setMinimumWidth(200)
        apply_btn = QPushButton(tr('Applica tema'))
        apply_btn.setProperty("primary", True)
        apply_btn.clicked.connect(lambda: (self.s.apply_theme(tc.currentData()), self._rebuild()))
        th.addWidget(tc)
        th.addWidget(apply_btn)
        f.addRow(tr('Tema predefinito'), theme_row)
        f.addRow("", self._hint(tr('Applicare un tema sostituisce tutti i colori, anche quelli dello sfondo e del timer (pagine Sfondo e pannelli e Display del timer).')))
        for title, keys in THEME_COLOR_GROUPS:
            v.addSpacing(10)
            h = QLabel(title)
            h.setProperty("heading", True)
            v.addWidget(h)
            self._color_grid(v, keys)
        v.addStretch(1)
        return w

    def _page_background(self):
        w, v = self._page(tr('Sfondo e pannelli'), tr('Colore e bagliori dello sfondo, immagine, trasparenza dei pannelli e animazioni.'))
        f = self._section(v, tr('SFONDO'))
        self._color_grid(v, BACKGROUND_COLOR_KEYS)
        f = self._form(v)
        f.addRow(tr('Sfondo sfumato'), self._check("bg_gradient", tr('Bagliori di colore sullo sfondo')))
        f.addRow(tr('Intensità bagliori'), self._slider("bg_glow", 0, 150))

        f = self._section(v, tr('IMMAGINE DI SFONDO'))
        img_row = QWidget()
        ih = QHBoxLayout(img_row)
        ih.setContentsMargins(0, 0, 0, 0)
        self.img_label = QLabel(os.path.basename(self.s["bg_image"]) or tr('nessuna'))
        pick = QPushButton(tr('Scegli...'))
        clear = QPushButton(tr('Rimuovi'))
        pick.clicked.connect(self._pick_image)
        clear.clicked.connect(lambda: (self.s.set("bg_image", ""), self.img_label.setText(tr('nessuna'))))
        ih.addWidget(self.img_label, 1)
        ih.addWidget(pick)
        ih.addWidget(clear)
        f.addRow(tr('Immagine'), img_row)
        f.addRow(tr('Opacità immagine'), self._slider("bg_image_opacity", 0, 100))
        f.addRow(tr('Adattamento'), self._combo("bg_image_mode", [
            ("cover", tr('Riempi (ritaglia)')), ("contain", tr('Adatta')), ("stretch", tr('Allunga')),
            ("tile", tr('Affianca')), ("center", tr('Centra'))]))

        f = self._section(v, tr('PANNELLI'))
        f.addRow(tr('Opacità dei pannelli'), self._slider("panel_opacity", 10, 100))
        f.addRow(tr('Arrotondamento angoli'), self._spin("corner_radius", 0, 28, " px"))

        f = self._section(v, tr('ANIMAZIONI'), tr('Durante la solve le animazioni si fermano sempre: il timer non ne risente.'))
        f.addRow(tr('Animazioni'), self._check("animations", tr('Transizioni di pulsanti, pagine, grafici, finestre e avvio')))
        f.addRow(tr('Avvio'), self._check("startup_animation", tr('Logo animato all\'apertura dell\'app')))
        f.addRow(tr('Velocità'), self._combo("animation_speed", [
            (70, tr('Rapide')), (100, tr('Normali')), (140, tr('Lente'))]))
        v.addStretch(1)
        return w

    def _pick_image(self):
        path, _ = QFileDialog.getOpenFileName(self, tr('Immagine di sfondo'), "",
                                              tr('Immagini (*.png *.jpg *.jpeg *.bmp *.gif *.webp)'))
        if path:
            self.s.set("bg_image", path)
            self.img_label.setText(os.path.basename(path))

    def _page_display(self):
        w, v = self._page(tr('Display del timer'), tr('Font, dimensione, alone e colori del tempo grande.'))
        f = self._section(v, tr('CIFRE'))
        f.addRow(tr('Font del timer'), self._font_combo("timer_font_family"))
        f.addRow(tr('Spessore'), self._combo("timer_font_weight", [
            (300, tr('Sottile')), (400, tr('Normale')), (500, tr('Medio')), (600, tr('Semi-grassetto')), (700, tr('Grassetto')),
            (800, tr('Extra-grassetto'))]))
        f.addRow(tr('Stile'), self._check("timer_seven_segment", tr('Display digitale a 7 segmenti')))
        f.addRow(tr('Dimensione'), self._slider("timer_size", 40, 160))
        f.addRow(tr('Alone'), self._check("timer_glow", tr('Alone colorato attorno al tempo (pronto, ispezione)')))

        v.addSpacing(10)
        h = QLabel(tr('COLORI DEL TIMER'))
        h.setProperty("heading", True)
        v.addWidget(h)
        self._color_grid(v, TIMER_COLOR_KEYS)
        v.addStretch(1)
        return w

    def _page_scale(self):
        w, v = self._page(tr('Scala e testo'), tr("Grandezza di tutta l'interfaccia e dei testi."))
        f = self._section(v, tr("SCALA DELL'INTERFACCIA"))
        cb = QComboBox()
        scales = sorted(set(UI_SCALES) | {int(self.s["ui_scale"])})
        for pct in scales:
            cb.addItem(f"{pct}%" + (tr('  (predefinita)') if pct == 100 else ""), pct)
        cb.setCurrentIndex(max(0, cb.findData(int(self.s["ui_scale"]))))
        cb.setMinimumWidth(200)
        cb.currentIndexChanged.connect(lambda i: (self.s.set("ui_scale", cb.itemData(i)), self._scale_info()))
        f.addRow(tr('Scala'), cb)
        self.scale_info = QLabel()
        self.scale_info.setWordWrap(True)
        self.scale_info.setMinimumWidth(400)
        f.addRow("", self.scale_info)
        self.scale_restart = QPushButton(tr('Riavvia ora per applicare'))
        self.scale_restart.setProperty("primary", True)
        self.scale_restart.clicked.connect(self._restart)
        f.addRow("", self.scale_restart)
        f.addRow("", self._hint(tr("Ingrandisce o riduce testi, pulsanti e grafici insieme. Si somma al ridimensionamento di Windows, che cambia da un monitor all'altro: se l'app ti sembra troppo grande o troppo piccola su uno schermo, regola qui. La scala si applica al riavvio dell'app.")))
        self._scale_info()

        f = self._section(v, tr('TESTO'))
        f.addRow(tr("Font dell'interfaccia"), self._font_combo("ui_font_family"))
        f.addRow(tr('Dimensione del testo'), self._spin("ui_font_size", 8, 16, " pt"))
        f.addRow(tr('Testo del dettaglio solve'), self._spin("detail_font_size", 8, 18, " pt"))
        v.addStretch(1)
        return w

    def _scale_info(self):
        applied = self.main.applied_scale
        chosen = int(self.s["ui_scale"])
        dpr = self.main.screen().devicePixelRatio() if self.main.screen() else 1.0
        windows = round(dpr / (applied / 100) * 100)
        text = tr('Questo monitor: Windows {0}%  ·  {1} {2}%', windows, APP_NAME, applied)
        if chosen != applied:
            text += tr('  →  {0}% dopo il riavvio', f'{chosen}')
        self.scale_info.setText(text)
        self.scale_restart.setVisible(chosen != applied)

    def _restart(self):
        self.accept()
        QTimer.singleShot(0, self.main.restart_app)

    # ================================================================== ALTRO
    def _page_language(self):
        from ..i18n import LANGUAGES, language
        from .icons import flag_icon
        w, v = self._page(tr("Lingua"), tr("Lingua dell'interfaccia, dei messaggi e dei documenti esportati."))
        f = self._section(v, tr("LINGUA"))
        combo = QComboBox()
        combo.setIconSize(QSize(24, 16))
        for code, label in LANGUAGES.items():
            combo.addItem(flag_icon(code), label, code)
        combo.setCurrentIndex(combo.findData(self.s["language"]))
        f.addRow(tr("Lingua"), combo)
        f.addRow("", self._hint(tr("La lingua si applica al riavvio. I tuoi nomi, commenti e ricostruzioni restano come li hai scritti.")))
        restart = QPushButton(tr("Riavvia ora per applicare"))
        restart.setProperty("primary", True)
        restart.setVisible(self.s["language"] != language())
        restart.clicked.connect(self._restart)
        combo.currentIndexChanged.connect(lambda: (self.s.set("language", combo.currentData()),
                                                   restart.setVisible(combo.currentData() != language())))
        f.addRow("", restart)
        v.addStretch(1)
        return w

    def _page_data(self):
        w, v = self._page(tr('Dati e backup'), tr('Sessioni, tempi, penalità, scramble, commenti e impostazioni sono salvati automaticamente in locale.'))
        f = self._section(v, tr('CARTELLA DEI DATI'))
        path = QLabel(data_dir())
        path.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        f.addRow(tr('Percorso'), path)
        open_btn = QPushButton(tr('Apri cartella'))
        open_btn.clicked.connect(lambda: QDesktopServices.openUrl(QUrl.fromLocalFile(data_dir())))
        f.addRow("", open_btn)
        n_s = len(self.main.store.sessions)
        n_t = sum(len(s.solves) for s in self.main.store.sessions)
        f.addRow(tr('Contenuto'), QLabel(tr('{0} sessioni, {1} tempi', f'{n_s}', f'{n_t}')))

        f = self._section(v, "BACKUP")
        exp = QPushButton(tr('Esporta backup (JSON)...'))
        imp = QPushButton(tr('Ripristina da backup...'))
        exp.clicked.connect(self._export)
        imp.clicked.connect(self._import_backup)
        f.addRow(tr('Esporta'), exp)
        f.addRow(tr('Ripristina'), imp)
        f.addRow("", self._hint(tr('Il backup contiene sessioni, gare, impostazioni, profilo, obiettivi, immagine del profilo e immagine di sfondo. Il ripristino sostituisce tutte le sessioni attuali con quelle del backup; i backup delle versioni precedenti funzionano ancora e lasciano com’è quello che non contengono.')))

        f = self._section(v, tr('IMPORTA DA CSTIMER'))
        cst = QPushButton(tr('Importa da csTimer...'))
        cst.clicked.connect(self._import_cstimer)
        f.addRow("csTimer", cst)
        f.addRow("", self._hint(tr('Usa il file creato da csTimer con “Esporta su file”. Le sessioni vengono aggiunte a quelle esistenti; quelle di eventi non supportati vengono saltate.')))
        v.addStretch(1)
        return w

    def _backup_extras(self) -> dict:
        """Profilo, obiettivi, immagine del profilo, immagine di sfondo e gare."""
        return pack_extras(self.main.personal.data, self.s.values, self.main.comp_store.to_data())

    def _export(self):
        path, _ = QFileDialog.getSaveFileName(self, tr('Esporta backup'), "lookahead_backup.json", "JSON (*.json)")
        if not path:
            return
        try:
            self.main.store.export_file(path, self.s.values, self._backup_extras())
        except OSError as e:
            message(self, "Backup", tr('Errore: {0}', f'{e}'), "error")
            return
        big = oversized_images(self.main.personal.data, self.s.values)
        if big:
            names = {"avatar": tr('immagine del profilo'), "background": tr('immagine di sfondo')}
            parts = ", ".join(f"{names[key]} ({mb} MB)" for key, mb in big)
            message(self, "Backup", tr('Backup esportato, ma senza: {0}. Le immagini oltre {1} MB non entrano nel '
                                       'backup: per salvarla scegline una più leggera e rifai il backup.',
                                       parts, f'{MAX_IMAGE_BYTES // 2 ** 20}'), "warning")
        else:
            message(self, "Backup", tr('Backup esportato: sessioni, gare, impostazioni, profilo, obiettivi e immagini.'),
                    "success")

    def _import_backup(self):
        path, _ = QFileDialog.getOpenFileName(self, tr('Ripristina backup'), "", "JSON (*.json)")
        if not path:
            return
        try:
            data = Store.read_backup(path)
        except Exception as e:
            message(self, tr('Ripristino'), tr('File non valido: {0}', f'{e}'), "error")
            return
        sessions, solves = backup_counts(data)
        text = tr('Sostituire tutte le sessioni attuali con le {0} sessioni ({1} tempi) del backup?', f'{sessions}', f'{solves}')
        if isinstance(data.get("personal"), dict):
            text += "\n" + tr('Anche profilo, obiettivi e immagine del profilo vengono sostituiti.')
        # le parti che mancano (backup delle versioni precedenti) restano come sono adesso
        comps = competition_count(data)
        if comps is not None:
            text += "\n" + tr('Anche le gare vengono sostituite ({0} nel backup).', f'{comps}')
        elif self.main.comp_store.rounds:
            text += "\n" + tr('Le gare attuali restano: il backup non le contiene.')
        if not confirm(self, tr('Ripristino'), text, tr('Sostituisci'), icon="copy"):
            return
        try:
            # copia di sicurezza di com'era prima, completa come un backup normale
            self.main.store.export_file(os.path.join(data_dir(), "prima_del_ripristino.json"), self.s.values,
                                        self._backup_extras())
        except OSError:
            pass
        self.main.store.replace_with(data)
        done = tr('Backup ripristinato.')
        if comps is not None:
            try:
                if not self.main.comp_store.replace_with(data["competitions"]):
                    done += "\n" + tr('Le gare del backup non si leggono: restano quelle di prima.')
            except OSError as e:
                message(self, tr('Ripristino'), str(e), "error")
        files = restore_files(data, os.path.join(data_dir(), "ripristino"))
        personal = restored_personal(data, files.get("avatar"))
        if personal is not None:
            self.main.personal.data.clear()
            self.main.personal.data.update(personal)
            try:
                self.main.personal.save()
            except OSError as e:
                message(self, tr('Ripristino'), str(e), "error")
        if isinstance(data.get("settings"), dict):
            if ask(self, tr('Ripristino'), tr('Ripristinare anche le impostazioni salvate nel backup?'), icon="gear"):
                settings = dict(data["settings"])
                # immagine di sfondo: quella scritta adesso (il percorso del backup può non esistere qui)
                settings["bg_image"] = files.get("background", settings.get("bg_image", ""))
                self.s.update_from(settings)
                self._rebuild()
        self.main.reload_all()
        message(self, tr('Ripristino'), done, "success")

    def _import_cstimer(self):
        path, _ = QFileDialog.getOpenFileName(self, tr('Importa da csTimer'), "", tr('File di csTimer (*.txt *.json);;Tutti (*)'))
        if not path:
            return
        try:
            n_s, n_t, skipped = self.main.store.import_cstimer(path)
        except Exception as e:
            message(self, tr('Importazione'), tr('Impossibile leggere il file: {0}', f'{e}'), "error")
            return
        self.main.reload_all()
        msg = tr('Importate {0} sessioni con {1} tempi.', f'{n_s}', f'{n_t}')
        if skipped:
            msg += tr('\n\nSaltate (evento non supportato):\n- ') + "\n- ".join(skipped)
        message(self, tr('Importazione'), msg, "success")

    def _page_keys(self):
        w, v = self._page(tr('Scorciatoie da tastiera'))
        rows = [
            (tr('SPAZIO'), tr('Tieni premuto e rilascia per partire; premi per fermare')),
            (tr('Qualsiasi tasto'), tr('Ferma il timer (se impostato)')),
            ("Esc", tr('Annulla ispezione o preparazione; esce da una casella di testo')),
            ("Ctrl+1 / Ctrl+2 / Ctrl+3", tr('Solve mostrata: nessuna penalità / +2 / DNF')),
            (tr('Ctrl+Canc'), tr('Elimina la solve mostrata')),
            ("Ctrl+Z / Ctrl+Y", tr("Rimette l'ultima solve eliminata / la elimina di nuovo")),
            ("Ctrl+F", tr('Cerca nella lista dei tempi (commento, tempi, date, dnf)')),
            ("Ctrl+→", tr('Nuovo scramble (Reroll)')),
            ("Ctrl+←", tr('Scramble precedente (Ultimo)')),
            ("← → ↑ ↓", tr("Porta davanti la faccia successiva dell'anteprima 3D (Anteprima e colori del puzzle)")),
            ("Ctrl+N", tr('Nuova sessione')),
            ("Ctrl+G", tr('Grafico della sessione')),
            ("Ctrl+P", tr('Profilo: record, andamento, confronti, attività')),
            ("Ctrl+D", tr('Riepilogo del giorno, della settimana, del mese')),
            ("Ctrl+,", tr('Impostazioni')),
            ("Alt+1 / Alt+2", tr('Timer (barra o Stackmat) / Manuale')),
            ("F11", tr('Grafico grande e Profilo: schermo intero')),
            ("F", tr('Modalità concentrazione: solo scramble e tempo (anche dal pulsante accanto allo scramble)')),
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
        v.addWidget(self._hint(tr('La barra spaziatrice non avvia il timer quando stai scrivendo in una casella di testo (es. il commento): clicca sul timer o premi Esc per tornare al timer.')))
        v.addStretch(1)
        return w

    def _page_about(self):
        w, v = self._page(f"{APP_NAME} {APP_VERSION}", tr('Timer per speedcubing ispirato a csTimer.'))
        text = (
            tr("<b>Scramble ufficiali (regolamento WCA, come TNoodle)</b><ul><li><b>3x3, 3x3 One-Handed</b>: stato casuale uniforme risolto con l'algoritmo two-phase; scramble di al massimo 21 mosse.</li><li><b>3x3 Blindfolded</b>: come il 3x3 più una delle 24 orientazioni casuali con mosse wide (Rw, Fw, Uw), reg. 4b3a.</li><li><b>2x2</b>: stato casuale (almeno 4 mosse dal risolto), 11 mosse in U/R/F scelte con lo stesso criterio ergonomico di TNoodle.</li><li><b>Pyraminx</b>: stato casuale (almeno 6 mosse), 11 mosse U/L/R/B più i tip.</li><li><b>Skewb</b>: stato casuale (almeno 7 mosse), 11 mosse R/U/L/B in notazione WCA.</li><li><b>Square-1</b>: stato casuale risolto in due fasi (forma e parità, poi permutazione) come TNoodle, nel formato (1,0) / (-3,3) / ...</li><li><b>Clock</b>: le 14 mosse WCA con una quantità casuale ciascuna (lo stato è casuale).</li><li><b>Megaminx</b>: 7 righe di mosse R++/D-- con U o U' alla fine (notazione di Pochmann, reg. 12d).</li><li><b>4x4</b>: 40 mosse casuali in notazione WCA (R, Rw, U, Uw...): lo scramble ufficiale random-state richiede un risolutore a tre fasi troppo pesante per Python.</li><li><b>Algorithm trainer</b>: stato casuale del caso risolto dal two-phase o dalla tabella del 2x2.</li></ul>Gli scramble sono generati in un processo separato e ne viene tenuta pronta una scorta di 10 per evento.<p><b>Fonti degli algoritmi dell'Algorithm trainer</b><ul><li><b>OLL, PLL, CLL</b> (e i PLL dello ZBLL): wiki di speedsolving.com.</li><li><b>COLL, ZBLS</b> (Chad Batten, Tao Yu), <b>ZBLL</b> (Jabari Nuruddin), <b>EG-1, EG-2</b> e <b>PBL</b>: Alg-Trainer di Tao Yu, github.com/tao-yu/Alg-Trainer, © 2017-2021 Tao Yu, licenza MIT (testo in assets/algsets/LICENSE-Alg-Trainer.txt).</li></ul>Per ogni caso c'è un algoritmo; lo stato del caso è calcolato dall'algoritmo stesso e i test controllano che ogni set sia completo e senza doppioni.</p>"))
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
        if confirm(self, tr('Ripristina'), tr('Ripristinare ai valori predefiniti la pagina “{0}”?', f'{label}'), tr('Ripristina'), danger=False, icon="reroll"):
            self.s.reset(key)
            self._rebuild()

    def _reset_all(self):
        if confirm(self, tr('Ripristina tutto'),
                   tr('Ripristinare TUTTE le impostazioni ai valori predefiniti?\nSessioni e tempi non vengono toccati.'),
                   tr('Ripristina tutto'), icon="reroll"):
            self.s.reset(None)
            self._rebuild()
