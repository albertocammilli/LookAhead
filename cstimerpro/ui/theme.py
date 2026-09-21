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


def build_stylesheet(s) -> str:
    c = s["colors"]
    r = int(s["corner_radius"])
    rs = max(2, r - 4)
    op = s["panel_opacity"] / 100.0
    size = int(s["ui_font_size"])
    down = _arrow_png(c["text_muted"], "down")
    up = _arrow_png(c["text_muted"], "up")
    check = _check_png("#ffffff" if is_dark(c["accent"]) or QColor(c["accent"]).saturation() > 120 else "#000000")
    accent_text = "#ffffff" if is_dark(c["accent"]) or QColor(c["accent"]).saturation() > 120 else "#000000"
    pressed = mix(c["button"], c["accent"], 0.35)
    return f"""
* {{
    color: {c['text']};
    outline: none;
}}
QMainWindow, QDialog, QMessageBox, QInputDialog {{
    background: {c['bg']};
}}
QWidget#Central {{ background: transparent; }}
QFrame[panel="true"] {{
    background: {rgba(c['panel'], op)};
    border: 1px solid {rgba(c['panel_border'], max(op, 0.4))};
    border-radius: {r}px;
}}
QLabel {{ background: transparent; border: none; }}
QLabel[muted="true"] {{ color: {c['text_muted']}; }}
QLabel[heading="true"] {{ color: {c['text_muted']}; font-weight: 600; letter-spacing: 0.5px; }}
QLabel[hint="true"] {{ color: {c['text_muted']}; font-size: {max(7, size - 1)}pt; }}

QPushButton, QToolButton {{
    background: {c['button']};
    color: {c['button_text']};
    border: 1px solid {mix(c['button'], c['panel_border'], 0.6)};
    border-radius: {rs}px;
    padding: 5px 11px;
}}
QPushButton:hover, QToolButton:hover {{ background: {c['button_hover']}; }}
QPushButton:pressed, QToolButton:pressed {{ background: {pressed}; }}
QPushButton:checked, QToolButton:checked {{
    background: {c['accent']};
    color: {accent_text};
    border-color: {c['accent']};
}}
QPushButton:disabled, QToolButton:disabled {{ color: {c['text_muted']}; background: {mix(c['button'], c['panel'], 0.5)}; }}
QPushButton[danger="true"]:hover {{ background: #d9434e; color: #ffffff; border-color: #d9434e; }}
QPushButton[flat="true"], QToolButton[flat="true"] {{ background: transparent; border: none; padding: 4px; }}
QPushButton[flat="true"]:hover, QToolButton[flat="true"]:hover {{ background: {rgba(c['button_hover'], 0.8)}; }}
QToolButton::menu-indicator {{ image: none; }}
QToolButton[iconOnly="true"], QPushButton[iconOnly="true"] {{ padding: 3px; }}

QLineEdit, QPlainTextEdit, QTextEdit, QSpinBox, QDoubleSpinBox, QComboBox {{
    background: {c['input_bg']};
    color: {c['input_text']};
    border: 1px solid {c['input_border']};
    border-radius: {rs}px;
    padding: 4px 8px;
    selection-background-color: {c['selection']};
    selection-color: {c['text']};
}}
QLineEdit:focus, QPlainTextEdit:focus, QTextEdit:focus, QSpinBox:focus, QDoubleSpinBox:focus {{
    border: 1px solid {c['accent']};
}}
QLineEdit[invalid="true"] {{ border: 2px solid #e5484d; }}
QPlainTextEdit[readonly="true"], QTextEdit[readonly="true"] {{ background: {rgba(c['panel_alt'], 0.9)}; border-color: {rgba(c['panel_border'], 0.9)}; }}
QComboBox {{ padding-right: 24px; }}
QComboBox:hover {{ border-color: {mix(c['input_border'], c['accent'], 0.5)}; }}
QComboBox::drop-down {{ border: none; width: 22px; }}
QComboBox::down-arrow {{ image: url("{down}"); width: 12px; height: 12px; margin-right: 6px; }}
QComboBox QAbstractItemView {{
    background: {c['panel']};
    color: {c['text']};
    border: 1px solid {c['panel_border']};
    selection-background-color: {c['selection']};
    padding: 4px;
    outline: none;
}}
QSpinBox::up-button, QSpinBox::down-button, QDoubleSpinBox::up-button, QDoubleSpinBox::down-button {{
    width: 16px; border: none; background: transparent;
}}
QSpinBox::up-arrow, QDoubleSpinBox::up-arrow {{ image: url("{up}"); width: 10px; height: 10px; }}
QSpinBox::down-arrow, QDoubleSpinBox::down-arrow {{ image: url("{down}"); width: 10px; height: 10px; }}

QTableView, QTableWidget, QListWidget, QTreeView {{
    background: transparent;
    alternate-background-color: {rgba(c['panel_alt'], 0.85)};
    border: none;
    gridline-color: transparent;
    selection-background-color: {c['selection']};
    selection-color: {c['text']};
}}
QTableView::item, QTableWidget::item {{ padding: 2px 6px; border: none; }}
QHeaderView {{ background: transparent; border: none; }}
QHeaderView::section {{
    background: transparent;
    color: {c['text_muted']};
    border: none;
    border-bottom: 1px solid {c['panel_border']};
    padding: 4px 6px;
    font-weight: 600;
}}
QTableCornerButton::section {{ background: transparent; border: none; }}
QListWidget::item {{ padding: 8px 10px; border-radius: {rs}px; margin: 1px 4px; }}
QListWidget::item:selected {{ background: {c['selection']}; color: {c['text']}; }}
QListWidget::item:hover:!selected {{ background: {rgba(c['button_hover'], 0.7)}; }}

QScrollArea {{ background: transparent; border: none; }}
QScrollArea > QWidget > QWidget {{ background: transparent; }}
QScrollBar:vertical {{ background: transparent; width: 10px; margin: 2px; }}
QScrollBar:horizontal {{ background: transparent; height: 10px; margin: 2px; }}
QScrollBar::handle {{ background: {rgba(c['text_muted'], 0.35)}; border-radius: 3px; min-height: 24px; min-width: 24px; }}
QScrollBar::handle:hover {{ background: {rgba(c['text_muted'], 0.6)}; }}
QScrollBar::add-line, QScrollBar::sub-line {{ width: 0; height: 0; }}
QScrollBar::add-page, QScrollBar::sub-page {{ background: transparent; }}

QCheckBox, QRadioButton {{ spacing: 8px; background: transparent; }}
QCheckBox::indicator, QRadioButton::indicator {{
    width: 16px; height: 16px;
    border: 1px solid {c['input_border']};
    background: {c['input_bg']};
    border-radius: 4px;
}}
QRadioButton::indicator {{ border-radius: 8px; }}
QCheckBox::indicator:checked {{ background: {c['accent']}; border-color: {c['accent']}; image: url("{check}"); }}
QRadioButton::indicator:checked {{ background: {c['accent']}; border-color: {c['accent']}; }}
QSlider::groove:horizontal {{ height: 4px; background: {c['input_border']}; border-radius: 2px; }}
QSlider::sub-page:horizontal {{ background: {c['accent']}; border-radius: 2px; }}
QSlider::handle:horizontal {{
    background: {c['text']}; width: 14px; height: 14px; margin: -6px 0; border-radius: 7px;
}}
QProgressBar {{
    background: {c['input_bg']}; border: 1px solid {c['input_border']}; border-radius: 4px;
    text-align: center; height: 10px;
}}
QProgressBar::chunk {{ background: {c['accent']}; border-radius: 3px; }}
QMenu {{
    background: {c['panel']}; border: 1px solid {c['panel_border']}; padding: 4px; border-radius: {rs}px;
}}
QMenu::item {{ padding: 6px 18px; border-radius: 4px; }}
QMenu::item:selected {{ background: {c['selection']}; }}
QMenu::separator {{ height: 1px; background: {c['panel_border']}; margin: 4px 8px; }}
QToolTip {{
    background: {c['panel']}; color: {c['text']}; border: 1px solid {c['panel_border']};
    padding: 6px; border-radius: 4px;
}}
QSplitter::handle {{ background: transparent; }}
QGroupBox {{
    border: 1px solid {c['panel_border']}; border-radius: {rs}px; margin-top: 14px; padding: 10px 8px 8px 8px;
}}
QGroupBox::title {{ subcontrol-origin: margin; left: 10px; padding: 0 4px; color: {c['text_muted']}; font-weight: 600; }}
QStackedWidget, QStackedWidget > QWidget {{ background: transparent; }}
"""
