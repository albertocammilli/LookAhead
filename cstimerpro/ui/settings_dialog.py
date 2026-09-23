"""Finestra delle impostazioni."""

from __future__ import annotations

import os

from PyQt6.QtCore import QSize, Qt, QTimer, QUrl
from PyQt6.QtGui import QDesktopServices, QFont
from PyQt6.QtWidgets import (QCheckBox, QComboBox, QDialog, QFileDialog, QFontComboBox, QFormLayout,
                             QGridLayout, QHBoxLayout, QLabel, QListWidget, QListWidgetItem,
                             QMessageBox, QProgressBar, QPushButton, QScrollArea, QSlider, QSpinBox,
                             QStackedWidget, QVBoxLayout, QWidget)

from .. import APP_NAME, APP_VERSION
from ..model import Store
from ..paths import data_dir
from ..settings import COLOR_KEYS, COLOR_LABELS, PUZZLE_COLOR_LABELS, THEMES
from .audio_input import list_input_devices
from .icons import ui_icon
from .puzzle_view import PuzzleView
from .widgets import ColorButton

PAGES = [
    ("timer", "Timer", "keyboard"),
    ("personal", "Spazio personale", "user"),
    ("stackmat", "Stackmat", "stackmat"),
    ("scramble", "Scramble e anteprima", "reroll"),
    ("stats", "Statistiche", "chart"),
    ("appearance", "Aspetto", "gear"),
    ("puzzle", "Colori dei puzzle", "cube3d"),
    ("data", "Dati", "copy"),
    ("keys", "Scorciatoie", "keyboard"),
    ("about", "Informazioni", "plus"),
]


class SettingsDialog(QDialog):
    def __init__(self, main):
        super().__init__(main)
        self.main = main
        self.s = main.settings
        self.setWindowTitle("Impostazioni")
        self.resize(940, 680)
        self.setMinimumSize(760, 520)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(16, 16, 16, 12)
        lay.setSpacing(10)
        body = QHBoxLayout()
        body.setSpacing(14)
        self.nav = QListWidget()
        self.nav.setFixedWidth(220)
        self.nav.setIconSize(QSize(18, 18))
        self.stack = QStackedWidget()
        body.addWidget(self.nav)
        body.addWidget(self.stack, 1)
        lay.addLayout(body, 1)
        bottom = QHBoxLayout()
        self.btn_reset_section = QPushButton("Ripristina questa sezione")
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
        self.nav.currentRowChanged.connect(self._page_changed)
        self._sm_widgets = None
        self._build_pages()
        self._page_changed(0)
        self.main.stackmat.level.connect(self._sm_level)
        self.main.stackmat.state.connect(self._sm_state)

    # ------------------------------------------------------------------ struttura
    def _build_pages(self, keep_row: int = 0):
        while self.stack.count():
            w = self.stack.widget(0)
            self.stack.removeWidget(w)
            w.deleteLater()
        self.nav.blockSignals(True)
        self.nav.clear()
        ic = self.s.color("text")
        self._built_pages = set()
        for key, label, icon in PAGES:
            it = QListWidgetItem(ui_icon(icon, ic), label)
            it.setData(Qt.ItemDataRole.UserRole, key)
            self.nav.addItem(it)
            page = QWidget()
            sc = QScrollArea()
            sc.setFrameShape(QScrollArea.Shape.NoFrame)
            sc.setWidgetResizable(True)
            sc.setWidget(page)
            self.stack.addWidget(sc)
        self.nav.blockSignals(False)
        self.nav.setCurrentRow(keep_row)
        self._page_changed(keep_row)

    def _page_changed(self, row):
        if not 0 <= row < len(PAGES):
            return
        if row not in self._built_pages:
            self._built_pages.add(row)
            self.stack.widget(row).setWidget(getattr(self, f'_page_{PAGES[row][0]}')())
        self.stack.setCurrentIndex(row)
        key = PAGES[row][0] if 0 <= row < len(PAGES) else ""
        self.btn_reset_section.setEnabled(key in ("timer", "stackmat", "scramble", "stats", "appearance", "puzzle", "personal"))

    @staticmethod
    def _page(title: str, subtitle: str = "") -> tuple[QWidget, QVBoxLayout]:
        from .widgets import panel
        w = panel()
        v = QVBoxLayout(w)
        v.setContentsMargins(20, 18, 20, 18)
        v.setSpacing(10)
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

    # ------------------------------------------------------------------ controlli collegati
    def _combo(self, key, options, cast=None):
        cb = QComboBox()
        for val, label in options:
            cb.addItem(label, val)
        cur = self.s[key]
        for i in range(cb.count()):
            if cb.itemData(i) == cur:
                cb.setCurrentIndex(i)
        cb.currentIndexChanged.connect(lambda i: self.s.set(key, cb.itemData(i)))
        cb.setMinimumWidth(240)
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
        fc.setMinimumWidth(240)
        return fc

    @staticmethod
    def _hint(text):
        h = QLabel(text)
        h.setProperty("hint", True)
        h.setWordWrap(True)
        h.setMinimumWidth(400)
        return h

    # ------------------------------------------------------------------ pagine
    def _page_timer(self):
        w, v = self._page("Timer", "Come si inseriscono i tempi e come si comporta il timer.")
        f = self._form(v)
        f.addRow("Inserimento tempi", self._combo("input_method", [
            ("space", "Barra spaziatrice"), ("manual", "Manuale (digitando il tempo)"),
            ("stackmat", "Timer reale (Stackmat via jack audio)")]))
        f.addRow("Tenere premuta la barra per", self._combo("hold_time", [
            (0.0, "0 s (parte al rilascio)"), (0.3, "0,3 s (come csTimer)"), (0.55, "0,55 s"), (1.0, "1 s")]))
        f.addRow("Fermare il timer con", self._combo("stop_key", [
            ("any", "Qualsiasi tasto"), ("space", "Solo la barra spaziatrice")]))
        f.addRow("Aggiornamento del timer", self._combo("timer_update", [
            ("realtime", "In tempo reale"), ("0.1", "Ogni 0,1 s"), ("seconds", "Solo i secondi"),
            ("inspection", "Mostra solo “In corso”"), ("none", "Nascosto durante la solve")]))
        f.addRow("Precisione", self._check("millis", "Usa i millesimi (0.001) invece dei centesimi"))
        f.addRow("Separatore decimale", self._combo("decimal_sep", [(".", "Punto (12.34)"), (",", "Virgola (12,34)")]))
        f.addRow("", self._hint("In inserimento manuale sono accettati sempre sia il punto sia la virgola. "
                                "Con il “+” finale il tempo scritto comprende già il +2: "
                                "16.48+ vale 16.48 con 14.48 sul timer."))
        f.addRow("Numero senza separatore", self._combo("int_unit", [
            ("cs", "Ultime due cifre = centesimi (1234 = 12.34)"),
            ("s", "Secondi (12 = 12.00)"), ("ms", "Millisecondi (12340 = 12.34)")]))
        f.addRow("Ispezione WCA", self._check("inspection", "15 secondi di ispezione (+2 oltre 15 s, DNF oltre 17 s)"))
        f.addRow("", self._hint("L'ispezione non si applica mai al 3x3 Blindfolded."))
        f.addRow("Avviso a 8 s e 12 s", self._combo("inspection_alert", [
            ("none", "Nessuno"), ("visual", "Solo a schermo"), ("beep", "Suono"), ("voice", "Voce")]))
        f.addRow("Durante la solve", self._check("hide_while_timing", "Nascondi tutto tranne il timer"))
        f.addRow("Eliminazione", self._check("confirm_delete", "Chiedi conferma prima di eliminare una solve"))
        v.addStretch(1)
        return w

    def _page_stackmat(self):
        w, v = self._page("Stackmat", "Timer per speedcubing collegato con un cavo jack 3,5 mm all'ingresso "
                                      "microfono (SpeedStacks Gen2-Gen5, QiYi Speedcube Timer e compatibili).")
        f = self._form(v)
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
        self.sm_activate = QPushButton("Usa lo Stackmat come metodo di inserimento")
        self.sm_activate.clicked.connect(lambda: self.s.set("input_method", "stackmat"))
        f.addRow("", self.sm_activate)
        self._sm_widgets = True
        self.stackmat_status(self.main._stackmat_code, getattr(self.main, "_stackmat_text", "Stackmat non attivo"))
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
        colors = {"ok": "#2ee07a", "nosignal": "#ffb020", "error": "#ff4d5e", "nodevice": "#ff4d5e",
                  "off": "#777777"}
        try:
            self.sm_dot.setStyleSheet(f"background: {colors.get(code, '#777')}; border-radius: 7px;")
            self.sm_text.setText(text)
            self.sm_activate.setVisible(self.s["input_method"] != "stackmat")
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
            from ..timefmt import format_ms
            heads = {" ": "in corsa", "S": "fermo", "I": "azzerato", "A": "pronto", "L": "mano sinistra",
                     "R": "mano destra", "C": "due mani"}
            t = format_ms(st.time_ms, st.unit == 1, self.s["decimal_sep"])
            self.sm_time.setText(f"{t}   ({heads.get(st.head, st.head)})")
        except RuntimeError:
            pass

    def _page_personal(self):
        w, v = self._page('Spazio personale')
        f = self._form(v)
        f.addRow('Riquadri', self._check('dashboard_show', 'Mostra lo spazio personale'))
        b = QPushButton('Scegli e riordina i riquadri…')
        b.clicked.connect(self.main.dashboard.customize)
        f.addRow('', b)
        f.addRow('Confronto con il solito', self._spin('improvement_days', 1, 365, ' giorni'))
        f.addRow('Streak', self._check('streak_animation', 'Anima la fiammella'))
        f.addRow('Record', self._check('notify_records', 'Mostra notifiche dopo una solve'))
        f.addRow('Ambito dei record', self._check('notify_session_only', 'Confronta solo la sessione corrente'))
        for key, label in [('single', 'Singolo'), ('ao5', 'ao5'), ('ao12', 'ao12'),
                           ('day', 'Giorno'), ('week', 'Settimana'), ('month', 'Mese')]:
            f.addRow(label, self._check('notify_' + key, 'Abilitato'))
        f.addRow('Obiettivi', self._check('notify_goals', 'Celebra gli obiettivi completati'))
        f.addRow('Durata notifiche', self._spin('notification_seconds', 2, 15, ' s'))
        b = QPushButton('Modifica profilo e obiettivi…')
        b.clicked.connect(lambda: self.main.dashboard.open_personal())
        f.addRow('', b)
        v.addStretch(1)
        return w

    def _page_scramble(self):
        w, v = self._page("Scramble e anteprima")
        f = self._form(v)
        f.addRow('Rotazione 3D', self._check('preview_spin', 'Ruota lentamente a riposo'))
        f.addRow('Velocità di rotazione', self._spin('preview_spin_speed', 1, 30, ' °/s'))
        f.addRow("Font dello scramble", self._font_combo("scramble_font_family"))
        f.addRow("Grassetto", self._check("scramble_bold", "Scramble in grassetto"))
        f.addRow("Dimensione massima", self._spin("scramble_font_max", 8, 60, " pt"))
        f.addRow("Dimensione minima", self._spin("scramble_font_min", 6, 40, " pt"))
        f.addRow("", self._hint("Lo scramble resta su una riga riducendo il font fino alla dimensione minima; "
                                "va a capo solo se non c'è altro modo."))
        f.addRow("Allineamento", self._combo("scramble_align", [
            ("left", "A sinistra"), ("center", "Centrato"), ("right", "A destra")]))
        f.addRow("Clic sullo scramble", self._combo("scramble_click", [
            ("none", "Nessuna azione"), ("copy", "Copia negli appunti"), ("next", "Nuovo scramble")]))
        f.addRow("Anteprima", self._check("preview_show",
                                          "Mostra il puzzle scramblato accanto al tempo prima di partire"))
        f.addRow("Vista predefinita", self._combo("preview_mode", [("3d", "3D ruotabile"), ("2d", "Net 2D")]))
        f.addRow("Dimensione anteprima", self._slider("preview_size", 60, 150))
        v.addStretch(1)
        return w

    def _page_stats(self):
        w, v = self._page("Statistiche", "ao5 e ao12 escludono il tempo migliore e il peggiore, ao100 i 5 migliori "
                                          "e i 5 peggiori, ao1000 i 50 migliori e i 50 peggiori. Un DNF conta "
                                          "come il tempo peggiore; se i DNF sono più degli esclusi la media è DNF.")
        f = self._form(v)
        f.addRow("Lista dei tempi", self._check("list_newest_first", "Tempi più recenti in alto"))
        f.addRow("Record personali", self._check("highlight_pb", "Evidenzia i PB nella lista"))
        f.addRow("Riepilogo", self._check("show_summary", "Mostra numero di solve e media della sessione"))
        f.addRow("Grafico", self._check("chart_show", "Mostra il grafico dell'andamento sotto la lista dei tempi"))
        f.addRow("Grafico grande e Profilo", self._combo("large_view_mode", [
            ("embedded", "Nella finestra principale"),
            ("window", "In finestre separate")]))
        f.addRow("", self._hint("Scegli dove aprire il grafico grande e il Profilo. La scelta si applica "
                                "alla prossima apertura."))
        v.addStretch(1)
        return w

    def _page_appearance(self):
        w, v = self._page("Aspetto", "Tutti i colori, lo sfondo e i font dell'interfaccia.")
        f = self._form(v)
        theme_row = QWidget()
        th = QHBoxLayout(theme_row)
        th.setContentsMargins(0, 0, 0, 0)
        tc = QComboBox()
        for k, t in THEMES.items():
            tc.addItem(t["label"], k)
        tc.setCurrentIndex(max(0, tc.findData(self.s["theme"])))
        apply_btn = QPushButton("Applica tema")
        apply_btn.clicked.connect(lambda: (self.s.apply_theme(tc.currentData()), self._rebuild()))
        th.addWidget(tc)
        th.addWidget(apply_btn)
        f.addRow("Tema predefinito", theme_row)
        f.addRow("", self._hint("Applicare un tema sostituisce i colori qui sotto."))

        grid = QGridLayout()
        grid.setHorizontalSpacing(14)
        grid.setVerticalSpacing(8)
        for i, key in enumerate(COLOR_KEYS):
            r, c = divmod(i, 2)
            lab = QLabel(COLOR_LABELS.get(key, key))
            btn = ColorButton(self.s.color(key))
            btn.color_changed.connect(lambda col, k=key: self.s.set_color(k, col))
            grid.addWidget(btn, r, c * 2)
            grid.addWidget(lab, r, c * 2 + 1)
        grid.setColumnStretch(1, 1)
        grid.setColumnStretch(3, 1)
        v.addWidget(QLabel("Colori"))
        v.addLayout(grid)

        f2 = self._form(v)
        f2.addRow("Sfondo sfumato", self._check("bg_gradient", "Bagliori di colore sullo sfondo"))
        f2.addRow("Intensità bagliori", self._slider("bg_glow", 0, 150))
        f2.addRow("Alone del timer", self._check("timer_glow",
                                                 "Alone colorato attorno al tempo (pronto, ispezione)"))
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
        f2.addRow("Immagine di sfondo", img_row)
        f2.addRow("Opacità immagine", self._slider("bg_image_opacity", 0, 100))
        f2.addRow("Adattamento immagine", self._combo("bg_image_mode", [
            ("cover", "Riempi (ritaglia)"), ("contain", "Adatta"), ("stretch", "Allunga"),
            ("tile", "Affianca"), ("center", "Centra")]))
        f2.addRow("Opacità dei pannelli", self._slider("panel_opacity", 10, 100))
        f2.addRow("Arrotondamento angoli", self._spin("corner_radius", 0, 28, " px"))
        f2.addRow("Font interfaccia", self._font_combo("ui_font_family"))
        f2.addRow("Dimensione testo", self._spin("ui_font_size", 8, 16, " pt"))
        f2.addRow("Font del timer", self._font_combo("timer_font_family"))
        f2.addRow("Spessore font timer", self._combo("timer_font_weight", [
            (300, "Sottile"), (400, "Normale"), (500, "Medio"), (600, "Semi-grassetto"), (700, "Grassetto"),
            (800, "Extra-grassetto")]))
        f2.addRow("Stile del timer", self._check("timer_seven_segment", "Display digitale a 7 segmenti"))
        f2.addRow("Dimensione del timer", self._slider("timer_size", 40, 160))
        f2.addRow("Testo del dettaglio solve", self._spin("detail_font_size", 8, 18, " pt"))
        v.addStretch(1)
        return w

    def _pick_image(self):
        path, _ = QFileDialog.getOpenFileName(self, "Immagine di sfondo", "",
                                              "Immagini (*.png *.jpg *.jpeg *.bmp *.gif *.webp)")
        if path:
            self.s.set("bg_image", path)
            self.img_label.setText(os.path.basename(path))

    def _page_puzzle(self):
        w, v = self._page("Colori dei puzzle", "Schema WCA: bianco sopra e verde davanti per cubi e Skewb; "
                                                "Pyraminx con giallo sotto e verde davanti.")
        prev_row = QHBoxLayout()
        self._previews = []
        for kind, label in (("cube3", "Cubo"), ("skewb", "Skewb"), ("pyraminx", "Pyraminx")):
            col = QVBoxLayout()
            pv = PuzzleView()
            pv.setFixedSize(190, 140)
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
            if kind == "pyraminx":
                cols = [self.s.puzzle_color(f"pyra_{f}") for f in "FLRD"]
            elif kind == "skewb":
                cols = [self.s.puzzle_color(f"skewb_{f}") for f in "URFDLB"]
            else:
                cols = [self.s.puzzle_color(f"cube_{f}") for f in "URFDLB"]
            pv.set_colors(cols, self.s.puzzle_color("puzzle_body"))

    def _page_data(self):
        w, v = self._page("Dati", "Sessioni, tempi, penalità, scramble, commenti e impostazioni sono salvati "
                                  "automaticamente in locale.")
        f = self._form(v)
        path = QLabel(data_dir())
        path.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        f.addRow("Cartella dei dati", path)
        open_btn = QPushButton("Apri cartella")
        open_btn.clicked.connect(lambda: QDesktopServices.openUrl(QUrl.fromLocalFile(data_dir())))
        f.addRow("", open_btn)
        n_s = len(self.main.store.sessions)
        n_t = sum(len(s.solves) for s in self.main.store.sessions)
        f.addRow("Contenuto", QLabel(f"{n_s} sessioni, {n_t} tempi"))
        exp = QPushButton("Esporta backup (JSON)...")
        imp = QPushButton("Ripristina da backup...")
        cst = QPushButton("Importa da csTimer...")
        exp.clicked.connect(self._export)
        imp.clicked.connect(self._import_backup)
        cst.clicked.connect(self._import_cstimer)
        f.addRow("Backup", exp)
        f.addRow("", imp)
        f.addRow("", self._hint("Il ripristino sostituisce tutte le sessioni attuali con quelle del backup."))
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
            ("Ctrl+→", "Nuovo scramble (Reroll)"),
            ("Ctrl+←", "Scramble precedente (Ultimo)"),
            ("Ctrl+N", "Nuova sessione"),
            ("Ctrl+G", "Grafico della sessione a schermo intero"),
            ("Ctrl+P", "Profilo: record, andamento, confronti, attività"),
            ("Ctrl+D", "Riepilogo del giorno, della settimana, del mese"),
            ("Ctrl+,", "Impostazioni"),
            ("Alt+1 / Alt+2 / Alt+3", "Barra spaziatrice / Manuale / Stackmat"),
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
        v.addLayout(g)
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
            "<li><b>Skewb</b>: stato casuale (almeno 7 mosse), 11 mosse R/U/L/B in notazione WCA.</li></ul>"
            "Gli scramble sono generati in un processo separato e ne viene tenuta pronta una scorta di 10 per "
            "evento. Il 4x4 non è incluso: lo scramble ufficiale random-state richiede un risolutore a tre fasi "
            "troppo pesante per Python.")
        lab = QLabel(text)
        lab.setWordWrap(True)
        lab.setTextFormat(Qt.TextFormat.RichText)
        v.addWidget(lab)
        v.addStretch(1)
        return w

    # ------------------------------------------------------------------ reset
    def _rebuild(self):
        row = self.nav.currentRow()
        self._sm_widgets = None
        QTimer.singleShot(0, lambda: self._build_pages(row))

    def _reset_section(self):
        key = PAGES[self.nav.currentRow()][0]
        label = PAGES[self.nav.currentRow()][1]
        if QMessageBox.question(self, "Ripristina", f"Ripristinare ai valori predefiniti la sezione "
                                                    f"“{label}”?") == QMessageBox.StandardButton.Yes:
            self.s.reset(key)
            self._rebuild()

    def _reset_all(self):
        if QMessageBox.question(self, "Ripristina tutto",
                                "Ripristinare TUTTE le impostazioni ai valori predefiniti?\n"
                                "Sessioni e tempi non vengono toccati.") == QMessageBox.StandardButton.Yes:
            self.s.reset(None)
            self._rebuild()
