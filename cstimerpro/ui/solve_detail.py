"""Pannello della colonna destra: dettaglio della solve corrente o selezionata."""

from __future__ import annotations

from cstimerpro.i18n import qt_locale_name

from cstimerpro.i18n import tr

from PyQt6.QtCore import QDateTime, QLocale, QSize, Qt
from PyQt6.QtGui import QFont
from PyQt6.QtWidgets import QFrame, QHBoxLayout, QLabel, QPushButton, QSizePolicy, QVBoxLayout

from ..timefmt import PEN_DNF, PEN_OK, PEN_PLUS2, format_ms, format_solve, truncate
from .icons import ui_icon
from .widgets import AutoTextBox, panel

_LOCALE = QLocale(qt_locale_name())


class SolveDetail:
    """Costruisce il pannello (QFrame) e ne gestisce il contenuto: tempo, penalità,
    posizione nella classifica dei PB, caso dell'allenamento, data, scramble,
    commento e ricostruzione."""

    def __init__(self):
        self.frame = panel()
        self.frame.setSizePolicy(QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Maximum)
        lay = QVBoxLayout(self.frame)
        lay.setContentsMargins(18, 16, 18, 18)
        lay.setSpacing(6)

        head = QHBoxLayout()
        self.title = QLabel(tr('NESSUNA SOLVE'))
        self.title.setProperty("heading", True)
        head.addWidget(self.title, 1)
        self.event_chip = QLabel()
        self.event_chip.setProperty("chip", True)
        self.event_chip.hide()
        head.addWidget(self.event_chip)
        lay.addLayout(head)
        lay.addSpacing(4)

        self.time_label = QLabel("-")
        f = QFont()
        f.setPointSize(30)
        f.setWeight(QFont.Weight.DemiBold)
        self.time_label.setFont(f)
        self.time_label.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        lay.addWidget(self.time_label)
        self.raw_label = QLabel()
        self.raw_label.setProperty("hint", True)
        lay.addWidget(self.raw_label)
        # classifica dei PB (PB2 singolo, PB3 ao5...) e caso dell'allenamento
        self.tags = QLabel()
        self.tags.setTextFormat(Qt.TextFormat.RichText)
        self.tags.setWordWrap(True)
        self.tags.hide()
        lay.addWidget(self.tags)
        lay.addSpacing(6)

        row = QHBoxLayout()
        row.setSpacing(6)
        self.btn_plus2 = QPushButton("+2")
        self.btn_dnf = QPushButton("DNF")
        self.btn_delete = QPushButton()
        self.btn_delete.setProperty("danger", True)
        self.btn_delete.setProperty("iconOnly", True)
        self.btn_delete.setToolTip(tr('Elimina questa solve (Ctrl+Canc; Ctrl+Z la rimette)'))
        for b in (self.btn_plus2, self.btn_dnf):
            b.setCheckable(True)
            b.setMinimumWidth(64)
            b.setFixedHeight(32)
            b.setCursor(Qt.CursorShape.PointingHandCursor)
        self.btn_plus2.setToolTip(tr('Attiva/disattiva la penalità +2 (Ctrl+2); un altro clic la toglie'))
        self.btn_dnf.setToolTip(tr('Attiva/disattiva il DNF (Ctrl+3); un altro clic lo toglie'))
        self.btn_delete.setFixedSize(38, 32)
        self.btn_delete.setIconSize(QSize(16, 16))
        self.btn_delete.setCursor(Qt.CursorShape.PointingHandCursor)
        row.addWidget(self.btn_plus2)
        row.addWidget(self.btn_dnf)
        row.addStretch(1)
        row.addWidget(self.btn_delete)
        for b in (self.btn_plus2, self.btn_dnf, self.btn_delete):
            b.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        lay.addLayout(row)

        line = QFrame()
        line.setFixedHeight(1)
        line.setObjectName("hairline")
        lay.addSpacing(8)
        lay.addWidget(line)
        self.hairline = line
        lay.addSpacing(4)

        self.date_box = self._field(lay, tr('DATA E ORA'), AutoTextBox(readonly=True))
        self.scr_box = self._field(lay, "SCRAMBLE", AutoTextBox(readonly=True))
        self.comment_box = self._field(lay, tr('COMMENTO'), AutoTextBox(readonly=False))
        self.comment_box.setPlaceholderText(tr('Aggiungi un commento...'))
        self.comment_box.setTabChangesFocus(True)
        self.recon_head = QLabel(tr('RICOSTRUZIONE'))
        self.recon_head.setProperty("heading", True)
        lay.addSpacing(6)
        recon_row = QHBoxLayout()
        recon_row.addWidget(self.recon_head, 1)
        self.btn_replay = QPushButton(tr('Riproduci'))
        self.btn_replay.setToolTip(tr('Riproduce la ricostruzione sul puzzle 3D'))
        self.btn_replay.setCursor(Qt.CursorShape.PointingHandCursor)
        self.btn_replay.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self.btn_replay.setIconSize(QSize(14, 14))
        recon_row.addWidget(self.btn_replay)
        lay.addLayout(recon_row)
        self.recon_box = AutoTextBox(readonly=False)
        self.recon_box.setPlaceholderText(tr('Le mosse della solve, una riga per fase: "R U R\' U\' // F2L 1"'))
        self.recon_box.setTabChangesFocus(True)
        lay.addWidget(self.recon_box)
        self.recon_info = QLabel()
        self.recon_info.setProperty("hint", True)
        self.recon_info.setWordWrap(True)
        self.recon_info.setTextFormat(Qt.TextFormat.RichText)
        lay.addWidget(self.recon_info)
        self._recon_widgets = (self.recon_head, self.btn_replay, self.recon_box, self.recon_info)
        self._loading = False
        self.set_enabled(False)

    @staticmethod
    def _field(lay, label, box):
        lbl = QLabel(label)
        lbl.setProperty("heading", True)
        lay.addSpacing(6)
        lay.addWidget(lbl)
        lay.addWidget(box)
        return box

    def set_icons(self, color: str, hair: str):
        self.btn_delete.setIcon(ui_icon("trash", color))
        self.btn_replay.setIcon(ui_icon("play", color))
        self.hairline.setStyleSheet(f"background: {hair}; border: none;")

    def set_fonts(self, family_mono: str, size: int):
        f = QFont(family_mono)
        f.setPointSize(size)
        f.setStyleHint(QFont.StyleHint.Monospace)
        self.scr_box.setFont(f)
        self.recon_box.setFont(f)
        g = QFont()
        g.setPointSize(size)
        self.date_box.setFont(g)
        self.comment_box.setFont(g)

    def set_enabled(self, on: bool):
        for w in (self.btn_plus2, self.btn_dnf, self.btn_delete, self.comment_box, self.recon_box):
            w.setEnabled(on)

    def show_solve(self, solve, number: int | None, event_name: str, millis: bool, sep: str,
                   is_last: bool = False):
        self._loading = True
        if solve is None:
            self.title.setText(tr('NESSUNA SOLVE'))
            self.event_chip.hide()
            self.time_label.setText("-")
            self.raw_label.setText(tr('Ancora nessun tempo in questa sessione'))
            self.raw_label.show()
            self.date_box.setPlainText("")
            self.scr_box.setPlainText("")
            self.comment_box.setPlainText("")
            self.recon_box.setPlainText("")
            self.btn_plus2.setChecked(False)
            self.btn_dnf.setChecked(False)
            self.set_enabled(False)
        else:
            self.set_enabled(True)
            self.title.setText(tr('ULTIMA SOLVE  ·  #{0}', f'{number}') if is_last else f"SOLVE #{number}")
            self.event_chip.setText(event_name)
            self.time_label.setText(format_solve(solve.raw, solve.penalty, millis, sep))
            raw = format_ms(truncate(solve.raw, millis), millis, sep)
            pen = {PEN_OK: tr('nessuna penalità'), PEN_PLUS2: tr('penalità +2'), PEN_DNF: "DNF"}[solve.penalty]
            # senza penalità il tempo del timer è quello grande qui sopra: non si ripete
            if solve.raw <= 0:
                self.raw_label.setText(tr('DNF senza tempo'))
            else:
                self.raw_label.setText(tr('tempo del timer {0}  ·  {1}', f'{raw}', f'{pen}'))
            self.raw_label.setVisible(solve.penalty != PEN_OK)
            dt = QDateTime.fromMSecsSinceEpoch(int(solve.date * 1000))
            self.date_box.setPlainText(_LOCALE.toString(dt, "dddd d MMMM yyyy, HH:mm:ss"))
            self.scr_box.setPlainText(solve.scramble or tr('(nessuno scramble)'))
            if self.comment_box.toPlainText() != solve.comment:
                self.comment_box.setPlainText(solve.comment)
            if self.recon_box.toPlainText() != solve.recon:
                self.recon_box.setPlainText(solve.recon)
            self.btn_plus2.setChecked(solve.penalty == PEN_PLUS2)
            self.btn_dnf.setChecked(solve.penalty == PEN_DNF)
        self._loading = False

    def set_tags(self, tags: list[str], pb_color: str, chip_bg: str):
        """Etichette sotto il tempo: classifica dei PB e caso dell'allenamento."""
        self.tags.setVisible(bool(tags))
        self.tags.setText("&nbsp;".join(
            f"<span style='background:{chip_bg}; color:{pb_color}; font-weight:700;'>&nbsp;{t}&nbsp;</span>"
            for t in tags))

    def set_recon(self, available: bool, info_html: str, can_play: bool):
        for w in self._recon_widgets:
            w.setVisible(available)
        self.recon_info.setText(info_html)
        self.recon_info.setVisible(available and bool(info_html))
        self.btn_replay.setEnabled(can_play)
