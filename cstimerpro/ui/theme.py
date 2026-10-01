"""Foglio di stile Qt generato dalle impostazioni."""

from __future__ import annotations

import os

from PyQt6.QtCore import QPointF, Qt
from PyQt6.QtGui import QColor, QPainter, QPixmap, QPolygonF

from ..paths import data_dir


def _arrow_png(color: str, direction: str) -> str:
    """Freccina per combo e spinbox, salvata come PNG (il QSS vuole un file)."""
    folder = os.path.join(data_dir(), "ui")
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, f"arrow_{direction}_{QColor(color).name()[1:]}.png")
    if not os.path.exists(path):
        pm = QPixmap(20, 20)
        pm.fill(Qt.GlobalColor.transparent)
        p = QPainter(pm)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QColor(color))
        if direction == "down":
            pts = [QPointF(4, 7), QPointF(16, 7), QPointF(10, 14)]
        else:
            pts = [QPointF(4, 13), QPointF(16, 13), QPointF(10, 6)]
        p.drawPolygon(QPolygonF(pts))
        p.end()
        pm.save(path)
    return path.replace("\\", "/")


def _check_png(color: str) -> str:
    folder = os.path.join(data_dir(), "ui")
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, f"check_{QColor(color).name()[1:]}.png")
    if not os.path.exists(path):
        from PyQt6.QtGui import QPen
        pm = QPixmap(32, 32)
        pm.fill(Qt.GlobalColor.transparent)
        p = QPainter(pm)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        p.setPen(QPen(QColor(color), 4.2, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap,
                      Qt.PenJoinStyle.RoundJoin))
        p.drawPolyline(QPolygonF([QPointF(8, 17), QPointF(14, 23), QPointF(25, 10)]))
        p.end()
        pm.save(path)
    return path.replace("\\", "/")


def rgba(hex_color: str, alpha: float = 1.0) -> str:
    c = QColor(hex_color)
    return f"rgba({c.red()},{c.green()},{c.blue()},{max(0.0, min(1.0, alpha)):.3f})"


def mix(a: str, b: str, t: float) -> str:
    ca, cb = QColor(a), QColor(b)
    r = round(ca.red() + (cb.red() - ca.red()) * t)
    g = round(ca.green() + (cb.green() - ca.green()) * t)
    bl = round(ca.blue() + (cb.blue() - ca.blue()) * t)
    return QColor(r, g, bl).name()


def is_dark(hex_color: str) -> bool:
    c = QColor(hex_color)
    return (0.299 * c.red() + 0.587 * c.green() + 0.114 * c.blue()) < 140


def accent_text_color(c: dict) -> str:
    """Colore del testo sopra la sfumatura di accento."""
    a = QColor(c["accent"])
    return "#ffffff" if is_dark(c["accent"]) or a.saturation() > 110 else "#101114"


def accent_gradient(c: dict, alpha: float = 1.0) -> str:
    return (f"qlineargradient(x1:0, y1:0, x2:1, y2:1, stop:0 {rgba(c['accent'], alpha)}, "
            f"stop:1 {rgba(c.get('accent2', c['accent']), alpha)})")


# colori dell'ultimo foglio di stile: li usano i disegni delle finestre (dialogs.Badge...)
ACTIVE: dict = {}


def build_stylesheet(s) -> str:
    c = s["colors"]
    ACTIVE.clear()
    ACTIVE.update(c)
    r = int(s["corner_radius"])
    rs = max(4, r - 6)                      # raggio dei controlli piccoli
    op = s["panel_opacity"] / 100.0
    size = int(s["ui_font_size"])
    down = _arrow_png(c["text_muted"], "down")
    up = _arrow_png(c["text_muted"], "up")
    on_accent = accent_text_color(c)
    check = _check_png(on_accent)
    t = c["text"]
    soft = rgba(t, 0.045)                   # superficie leggera (combo, pill)
    hover = rgba(t, 0.08)
    press = rgba(t, 0.13)
    hair = rgba(t, 0.08)                    # linee sottili
    dialog_bg = mix(c["bg"], c["panel"], 0.55)
    row_sel = mix(mix(c["bg"], c["panel"], 0.7), c["accent"], 0.28)   # selezione piena (niente sovrapposizioni)
    return f"""
* {{ color: {t}; outline: none; }}
QMainWindow {{ background: {c['bg']}; }}
QDialog, QMessageBox, QInputDialog {{ background: {dialog_bg}; }}
QTabWidget::pane {{ background: {dialog_bg}; border: 1px solid {hair}; border-radius: {r}px; }}
QTabWidget > QWidget > QWidget {{ background: {dialog_bg}; }}
QTabBar::tab {{ background: {soft}; color: {c['text_muted']}; padding: 9px 18px; border-radius: 10px; margin: 3px; }}
QTabBar::tab:selected {{ background: {accent_gradient(c, 0.9)}; color: {on_accent}; }}
QWidget#Central {{ background: transparent; }}

/* ---- pannelli "vetro" ---- */
QFrame[panel="true"] {{
    background: qlineargradient(x1:0, y1:0, x2:0, y2:1,
                stop:0 {rgba(mix(c['panel'], t, 0.025), op)}, stop:1 {rgba(c['panel'], op * 0.86)});
    border: 1px solid {rgba(c['panel_border'], max(0.35, op * 0.9))};
    border-radius: {r}px;
}}
/* voce trovata dalla ricerca delle impostazioni */
QLabel[found="true"], QCheckBox[found="true"] {{
    background: {rgba(c['accent'], 0.22)}; border-radius: {rs}px;
}}
QComboBox[found="true"], QPushButton[found="true"], QSpinBox[found="true"], QDoubleSpinBox[found="true"],
QLineEdit[found="true"] {{ border: 1px solid {c['accent']}; }}
/* riquadri che aprono una vista completa: il bordo si accende al passaggio del mouse */
QFrame[panel="true"][clickable="true"]:hover {{ border-color: {rgba(c['accent'], 0.6)}; }}
QLabel {{ background: transparent; border: none; }}
QLabel[muted="true"] {{ color: {c['text_muted']}; }}
QLabel[heading="true"] {{
    color: {c['text_muted']}; font-size: {max(7, size - 2)}pt; font-weight: 700; letter-spacing: 1.2px;
}}
QLabel[hint="true"] {{ color: {c['text_muted']}; font-size: {max(7, size - 1)}pt; }}
QLabel[brand="true"] {{ font-size: {size + 3}pt; font-weight: 700; letter-spacing: 0.3px; }}
QLabel[chip="true"] {{
    background: {soft}; border: 1px solid {hair}; border-radius: 12px;
    padding: 4px 12px; color: {c['text_muted']};
}}
QLabel[chipValue="true"] {{ color: {t}; font-weight: 600; }}
QLabel[statChip="true"] {{
    background: {soft}; border: 1px solid {hair}; border-radius: 22px;
    padding: 6px 24px; color: {c['text_muted']}; font-size: {size + 4}pt;
}}
QLabel[statChip="true"]:hover {{ background: {hover}; border-color: {rgba(c['accent'], 0.45)}; }}

/* ---- pulsanti ---- */
QPushButton, QToolButton {{
    background: {soft};
    color: {c['button_text']};
    border: 1px solid {hair};
    border-radius: {rs}px;
    padding: 6px 12px;
}}
QPushButton:hover, QToolButton:hover {{ border-color: {rgba(t, 0.14)}; }}
QPushButton:pressed, QToolButton:pressed {{ background: {press}; }}
QPushButton:checked, QToolButton:checked {{
    background: {accent_gradient(c)}; color: {on_accent}; border: 1px solid {rgba(c['accent'], 0.9)};
}}
QPushButton:disabled, QToolButton:disabled {{ color: {rgba(c['text_muted'], 0.6)}; background: {rgba(t, 0.025)}; }}
QPushButton[primary="true"] {{
    background: {accent_gradient(c)}; color: {on_accent}; border: none; font-weight: 600;
}}
QPushButton[danger="true"]:hover, QToolButton[danger="true"]:hover {{
    background: rgba(229,72,77,0.9); color: #ffffff; border-color: rgba(229,72,77,0.9);
}}
QPushButton[dangerSolid="true"] {{
    background: rgba(229,72,77,0.92); color: #ffffff; border: 1px solid rgba(229,72,77,0.95); font-weight: 600;
}}
QPushButton[primary="true"]:disabled, QPushButton[dangerSolid="true"]:disabled {{
    background: {rgba(t, 0.05)}; color: {rgba(c['text_muted'], 0.7)}; border: 1px solid {hair};
}}
/* finestre di dialogo (dialogs.py): titolo, piè di pagina, valore grande */
QLabel[dialogTitle="true"] {{ font-size: {size + 5}pt; font-weight: 700; }}
QLabel[dialogValue="true"] {{ font-size: {size + 14}pt; font-weight: 700; }}
QLabel[tileValue="true"] {{ font-size: {size + 3}pt; font-weight: 600; }}
QFrame[hairline="true"] {{ background: {hair}; border: none; max-height: 1px; min-height: 1px; }}
QLabel[emptyState="true"] {{ color: {c['text_muted']}; font-size: {size + 1}pt; padding: 24px; }}
QToolButton[ghost="true"], QPushButton[ghost="true"] {{
    background: transparent; border: 1px solid transparent; padding: 5px;
}}
QToolButton[ghost="true"]:hover, QPushButton[ghost="true"]:hover {{ border-color: transparent; }}
QToolButton[ghost="true"]:pressed, QPushButton[ghost="true"]:pressed {{ background: {press}; }}
QToolButton[iconOnly="true"], QPushButton[iconOnly="true"] {{ padding: 4px; }}
/* navigazione delle impostazioni */
QPushButton[nav="true"] {{
    background: transparent; border: 1px solid transparent; border-radius: {rs}px;
    padding: 5px 10px; text-align: left; color: {t};
}}
QPushButton[nav="true"]:hover {{ border-color: transparent; }}
QPushButton[nav="true"]:checked {{
    background: transparent; color: {on_accent}; border: 1px solid transparent;
}}
QLabel[navHeading="true"] {{
    color: {c['text_muted']}; font-size: {max(7, size - 2)}pt; font-weight: 700; letter-spacing: 1.2px;
    padding: 9px 10px 1px 10px;
}}
QToolButton::menu-indicator {{ image: none; width: 0; }}

/* controllo segmentato (metodo di inserimento, 2D/3D); la pillola accesa (anche della
   navigazione delle impostazioni) la disegna motion.SlidingIndicator, il velo del mouse
   dei pulsanti motion._StateLayer */
QFrame[segmented="true"] {{
    background: {rgba(t, 0.05)}; border: 1px solid {hair}; border-radius: {rs + 3}px;
}}
QToolButton[seg="true"] {{
    background: transparent; border: 1px solid transparent; border-radius: {rs}px;
    padding: 5px 6px; color: {c['text_muted']};
}}
QToolButton[seg="true"]:hover {{ border-color: transparent; color: {t}; }}
QToolButton[seg="true"]:checked {{
    background: transparent; color: {on_accent}; border: 1px solid transparent;
}}

/* pillole dei grafici (tempi, ao5, ao12...) */
QToolButton[pill="true"] {{
    background: transparent; border: 1px solid {hair}; border-radius: 11px;
    padding: 3px 9px 3px 7px; color: {c['text_muted']};
}}
QToolButton[pill="true"][small="true"] {{
    border-radius: 9px; padding: 1px 6px 1px 4px; font-size: {max(7, size - 2)}pt;
}}
QToolButton[pill="true"]:hover {{ color: {t}; }}
QToolButton[pill="true"]:checked {{
    background: {rgba(c['accent'], 0.14)}; border: 1px solid {rgba(c['accent'], 0.5)}; color: {t};
}}

/* ---- campi ---- */
QLineEdit, QPlainTextEdit, QTextEdit, QSpinBox, QDoubleSpinBox, QDateEdit {{
    background: {rgba(c['input_bg'], 0.75)};
    color: {c['input_text']};
    border: 1px solid {rgba(c['input_border'], 0.9)};
    border-radius: {rs}px;
    padding: 5px 9px;
    selection-background-color: {c['selection']};
    selection-color: {t};
}}
QLineEdit:hover, QTextEdit:hover, QPlainTextEdit:hover {{ border-color: {rgba(t, 0.18)}; }}
QLineEdit:focus, QPlainTextEdit:focus, QTextEdit:focus, QSpinBox:focus, QDoubleSpinBox:focus, QDateEdit:focus {{
    border: 1px solid {c['accent']};
}}
QLineEdit[bigInput="true"] {{
    background: {rgba(c['input_bg'], 0.55)}; border: 1px solid {rgba(t, 0.12)}; border-radius: {r}px;
    padding: 0px 16px;
}}
QLineEdit[bigInput="true"]:focus {{ border: 1px solid {rgba(c['accent'], 0.85)}; }}
QLineEdit[invalid="true"] {{ border: 2px solid #e5484d; }}
QPlainTextEdit[readonly="true"], QTextEdit[readonly="true"] {{
    background: {rgba(t, 0.035)}; border: 1px solid {rgba(t, 0.05)};
}}
QComboBox {{
    background: {soft}; color: {t};
    border: 1px solid {hair}; border-radius: {rs}px;
    padding: 6px 28px 6px 10px;
    selection-background-color: {c['selection']};
}}
QComboBox:hover {{ background: {hover}; border-color: {rgba(t, 0.14)}; }}
QComboBox:on {{ border-color: {rgba(c['accent'], 0.8)}; }}
QComboBox::drop-down {{ border: none; width: 26px; }}
QComboBox::down-arrow {{ image: url("{down}"); width: 12px; height: 12px; margin-right: 8px; }}
QComboBox QAbstractItemView {{
    background: {dialog_bg}; color: {t};
    border: 1px solid {rgba(c['panel_border'], 0.9)}; border-radius: {rs}px;
    selection-background-color: {rgba(c['accent'], 0.28)};
    padding: 4px; outline: none;
}}
QSpinBox::up-button, QSpinBox::down-button, QDoubleSpinBox::up-button, QDoubleSpinBox::down-button {{
    width: 16px; border: none; background: transparent;
}}
QSpinBox::up-arrow, QDoubleSpinBox::up-arrow {{ image: url("{up}"); width: 10px; height: 10px; }}
QDateEdit::drop-down {{ border: none; width: 24px; }}
QDateEdit::down-arrow {{ image: url("{down}"); width: 11px; height: 11px; margin-right: 6px; }}
QCalendarWidget QWidget {{ alternate-background-color: {rgba(t, 0.04)}; }}
QCalendarWidget QAbstractItemView {{
    background: transparent; color: {t}; selection-background-color: {rgba(c['accent'], 0.45)};
    selection-color: {t};
}}
QCalendarWidget QToolButton {{ background: transparent; border: none; color: {t}; padding: 4px 8px; }}
QCalendarWidget QWidget#qt_calendar_navigationbar {{ background: transparent; }}
QSpinBox::down-arrow, QDoubleSpinBox::down-arrow {{ image: url("{down}"); width: 10px; height: 10px; }}

/* ---- tabelle e liste ---- */
QTableView, QTableWidget, QListWidget, QTreeView {{
    background: transparent;
    alternate-background-color: {rgba(t, 0.022)};
    border: none;
    gridline-color: transparent;
    selection-background-color: {row_sel};
    selection-color: {t};
}}
QTableView::item, QTableWidget::item {{ padding: 2px 6px; border: none; }}
QTableView::item:selected {{ background: {row_sel}; color: {t}; }}
QHeaderView {{ background: transparent; border: none; }}
QHeaderView::section {{
    background: transparent; color: {c['text_muted']};
    border: none; border-bottom: 1px solid {hair};
    padding: 5px 6px; font-size: {max(7, size - 2)}pt; font-weight: 700; letter-spacing: 0.8px;
}}
QTableCornerButton::section {{ background: transparent; border: none; }}
QListWidget::item {{ padding: 9px 12px; border-radius: {rs}px; margin: 1px 4px; }}
QListWidget::item:selected {{ background: {accent_gradient(c, 0.9)}; color: {on_accent}; }}
QListWidget::item:hover:!selected {{ background: {hover}; }}

QScrollArea {{ background: transparent; border: none; }}
QScrollArea > QWidget > QWidget {{ background: transparent; }}
QScrollBar:vertical {{ background: transparent; width: 8px; margin: 4px 1px; }}
QScrollBar:horizontal {{ background: transparent; height: 8px; margin: 1px 4px; }}
QScrollBar::handle {{ background: {rgba(t, 0.16)}; border-radius: 3px; min-height: 28px; min-width: 28px; }}
QScrollBar::handle:hover {{ background: {rgba(t, 0.3)}; }}
QScrollBar::add-line, QScrollBar::sub-line {{ width: 0; height: 0; }}
QScrollBar::add-page, QScrollBar::sub-page {{ background: transparent; }}

/* ---- varie ---- */
QCheckBox, QRadioButton {{ spacing: 9px; background: transparent; }}
QCheckBox::indicator, QRadioButton::indicator {{
    width: 17px; height: 17px; border: 1px solid {rgba(t, 0.25)};
    background: {rgba(t, 0.04)}; border-radius: 5px;
}}
QRadioButton::indicator {{ border-radius: 9px; }}
QCheckBox::indicator:hover {{ border-color: {c['accent']}; }}
QCheckBox::indicator:checked {{ background: {accent_gradient(c)}; border-color: {c['accent']}; image: url("{check}"); }}
QRadioButton::indicator:checked {{ background: {accent_gradient(c)}; border-color: {c['accent']}; }}
QSlider::groove:horizontal {{ height: 4px; background: {rgba(t, 0.12)}; border-radius: 2px; }}
QSlider::sub-page:horizontal {{ background: {accent_gradient(c)}; border-radius: 2px; }}
QSlider::handle:horizontal {{
    background: {t}; width: 16px; height: 16px; margin: -6px 0; border-radius: 8px;
}}
QProgressBar {{
    background: {rgba(t, 0.06)}; border: none; border-radius: 4px; text-align: center; height: 8px;
}}
QProgressBar::chunk {{ background: {accent_gradient(c)}; border-radius: 4px; }}
QMenu {{
    background: {dialog_bg}; border: 1px solid {rgba(c['panel_border'], 0.9)};
    padding: 6px; border-radius: {rs + 2}px;
}}
QMenu::item {{ padding: 7px 22px 7px 14px; border-radius: {rs - 2}px; }}
QMenu::item:selected {{ background: {rgba(c['accent'], 0.25)}; }}
QMenu::separator {{ height: 1px; background: {hair}; margin: 5px 8px; }}
QToolTip {{
    background: {dialog_bg}; color: {t}; border: 1px solid {rgba(c['panel_border'], 0.9)};
    padding: 7px 10px; border-radius: 6px;
}}
QSplitter::handle {{ background: transparent; }}
QGroupBox {{
    border: 1px solid {hair}; border-radius: {rs}px; margin-top: 14px; padding: 10px 8px 8px 8px;
}}
QGroupBox::title {{ subcontrol-origin: margin; left: 10px; padding: 0 4px; color: {c['text_muted']}; font-weight: 600; }}
QStackedWidget, QStackedWidget > QWidget {{ background: transparent; }}
"""
