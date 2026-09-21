"""Impostazioni: valori predefiniti, temi e persistenza."""

from __future__ import annotations

import copy
import json
import os

from .model import atomic_write_json

# -- temi ------------------------------------------------------------------------------
# Chiavi colore comuni a tutti i temi.
THEMES: dict[str, dict] = {
    "dark": {
        "label": "Scuro moderno",
        "bg": "#15171c", "panel": "#1e2128", "panel_border": "#2c313b", "panel_alt": "#23262e",
        "text": "#e7e9ee", "text_muted": "#8b93a3", "accent": "#5b8cff",
        "button": "#2a2f39", "button_hover": "#353b47", "button_text": "#e7e9ee",
        "input_bg": "#171a20", "input_border": "#343a46", "input_text": "#e7e9ee",
        "selection": "#2f4a86", "pb": "#f5a524",
        "timer_idle": "#f2f4f8", "timer_hold": "#ff4d5e", "timer_ready": "#2ee07a",
        "timer_running": "#f2f4f8", "timer_inspect": "#ffb020", "timer_inspect_late": "#ff4d5e",
    },
    "light": {
        "label": "Chiaro moderno",
        "bg": "#eef0f4", "panel": "#ffffff", "panel_border": "#d9dde5", "panel_alt": "#f5f6f9",
        "text": "#1d2129", "text_muted": "#6b7382", "accent": "#2f6bff",
        "button": "#e9ecf2", "button_hover": "#dde2ea", "button_text": "#1d2129",
        "input_bg": "#ffffff", "input_border": "#c9cfd9", "input_text": "#1d2129",
        "selection": "#cfdcff", "pb": "#d97706",
        "timer_idle": "#1d2129", "timer_hold": "#e5484d", "timer_ready": "#18a957",
        "timer_running": "#1d2129", "timer_inspect": "#e08a00", "timer_inspect_late": "#e5484d",
    },
    "cstimer": {
        "label": "csTimer classico",
        "bg": "#eeffcc", "panel": "#ffdddd", "panel_border": "#e6b8b8", "panel_alt": "#ffe8e8",
        "text": "#000000", "text_muted": "#555555", "accent": "#0000ff",
        "button": "#ffdddd", "button_hover": "#ffc4c4", "button_text": "#000000",
        "input_bg": "#ffffff", "input_border": "#d0a0a0", "input_text": "#000000",
        "selection": "#ffbbbb", "pb": "#e65c00",
        "timer_idle": "#000000", "timer_hold": "#ff0000", "timer_ready": "#00bb00",
        "timer_running": "#000000", "timer_inspect": "#e08a00", "timer_inspect_late": "#ff0000",
    },
    "midnight": {
        "label": "Blu notte",
        "bg": "#0d1526", "panel": "#131e34", "panel_border": "#223253", "panel_alt": "#172440",
        "text": "#dbe6ff", "text_muted": "#7f93bd", "accent": "#35c2ff",
        "button": "#1b2a48", "button_hover": "#24375c", "button_text": "#dbe6ff",
        "input_bg": "#0f182b", "input_border": "#2a3d63", "input_text": "#dbe6ff",
        "selection": "#1f4f7a", "pb": "#ffc857",
        "timer_idle": "#e8f0ff", "timer_hold": "#ff5c7a", "timer_ready": "#3ff08b",
        "timer_running": "#e8f0ff", "timer_inspect": "#ffc857", "timer_inspect_late": "#ff5c7a",
    },
    "solarized": {
        "label": "Solarized scuro",
        "bg": "#002b36", "panel": "#073642", "panel_border": "#0f4a57", "panel_alt": "#0a3d4a",
        "text": "#eee8d5", "text_muted": "#93a1a1", "accent": "#268bd2",
        "button": "#0b4250", "button_hover": "#11505f", "button_text": "#eee8d5",
        "input_bg": "#00303b", "input_border": "#1b5a69", "input_text": "#eee8d5",
        "selection": "#1d5f73", "pb": "#b58900",
        "timer_idle": "#fdf6e3", "timer_hold": "#dc322f", "timer_ready": "#859900",
        "timer_running": "#fdf6e3", "timer_inspect": "#b58900", "timer_inspect_late": "#dc322f",
    },
}
COLOR_KEYS = [k for k in THEMES["dark"] if k != "label"]
COLOR_LABELS = {
    "bg": "Sfondo finestra", "panel": "Sfondo pannelli", "panel_border": "Bordo pannelli",
    "panel_alt": "Righe alternate / caselle", "text": "Testo", "text_muted": "Testo secondario",
    "accent": "Colore di accento", "button": "Pulsanti", "button_hover": "Pulsanti (hover)",
    "button_text": "Testo pulsanti", "input_bg": "Caselle di testo", "input_border": "Bordo caselle",
    "input_text": "Testo caselle", "selection": "Selezione", "pb": "Record personali (PB)",
    "timer_idle": "Timer: a riposo", "timer_hold": "Timer: tasto premuto (non pronto)",
    "timer_ready": "Timer: pronto", "timer_running": "Timer: in corsa",
    "timer_inspect": "Timer: ispezione", "timer_inspect_late": "Timer: ispezione oltre 15 s",
}

PUZZLE_COLOR_DEFAULTS = {
    # cubi e Skewb: bianco sopra, verde davanti (reg. 4d1, 4d5)
    "cube_U": "#ffffff", "cube_R": "#e3262f", "cube_F": "#1ab24b",
    "cube_D": "#ffd500", "cube_L": "#ff8a00", "cube_B": "#1f5fd6",
    "skewb_U": "#ffffff", "skewb_R": "#e3262f", "skewb_F": "#1ab24b",
    "skewb_D": "#ffd500", "skewb_L": "#ff8a00", "skewb_B": "#1f5fd6",
    # Pyraminx: verde davanti, giallo sotto (reg. 4d2), rosso a sinistra, blu a destra
    "pyra_F": "#1ab24b", "pyra_L": "#e3262f", "pyra_R": "#1f5fd6", "pyra_D": "#ffd500",
    "puzzle_body": "#111111",
}
PUZZLE_COLOR_LABELS = {
    "cube_U": "Cubo U (sopra)", "cube_R": "Cubo R (destra)", "cube_F": "Cubo F (davanti)",
    "cube_D": "Cubo D (sotto)", "cube_L": "Cubo L (sinistra)", "cube_B": "Cubo B (dietro)",
    "skewb_U": "Skewb U", "skewb_R": "Skewb R", "skewb_F": "Skewb F",
    "skewb_D": "Skewb D", "skewb_L": "Skewb L", "skewb_B": "Skewb B",
    "pyra_F": "Pyraminx F (davanti)", "pyra_L": "Pyraminx L (sinistra)",
    "pyra_R": "Pyraminx R (destra)", "pyra_D": "Pyraminx D (sotto)",
    "puzzle_body": "Plastica del puzzle",
}

DEFAULTS: dict = {
    # timer
    "input_method": "space",          # space | manual | stackmat
    "hold_time": 0.3,                 # s di pressione prima del "pronto"
    "stop_key": "any",                # any | space
    "timer_update": "realtime",       # realtime | 0.1 | seconds | inspection | none
    "millis": False,
    "inspection": False,
    "inspection_alert": "beep",       # none | visual | beep | voice
    "hide_while_timing": True,
    "confirm_delete": True,
    "decimal_sep": ".",
    "int_unit": "cs",                 # cs | s | ms (numero intero in inserimento manuale)
    # stackmat
    "stackmat_device": "",
    "stackmat_protocol": "stackmat",  # stackmat | moyu
    "stackmat_use_header": True,
    "stackmat_channel": 0,
    # scramble
    "scramble_font_family": "Cascadia Mono",
    "scramble_font_max": 26,
    "scramble_font_min": 12,
    "scramble_bold": False,
    "scramble_align": "center",       # left | center | right
    "scramble_click": "none",         # none | copy | next
    "preview_show": True,
    "preview_mode": "2d",             # 2d | 3d
    "preview_size": 230,
    # statistiche / lista
    "list_newest_first": True,
    "highlight_pb": True,
    "show_summary": True,
    # aspetto
    "theme": "dark",
    "colors": {k: v for k, v in THEMES["dark"].items() if k != "label"},
    "bg_image": "",
    "bg_image_opacity": 35,
    "bg_image_mode": "cover",         # cover | contain | stretch | tile | center
    "panel_opacity": 100,
    "corner_radius": 10,
    "ui_font_family": "Segoe UI",
    "ui_font_size": 10,
    "timer_font_family": "Bahnschrift",
    "timer_font_weight": 600,
    "timer_seven_segment": False,
    "timer_size": 100,                # % della dimensione automatica
    "detail_font_size": 10,
    "puzzle_colors": dict(PUZZLE_COLOR_DEFAULTS),
    # stato interfaccia
    "splitter_left": 330,
    "window_geometry": "",
    "window_maximized": False,
}

SECTIONS = {
    "timer": ["input_method", "hold_time", "stop_key", "timer_update", "millis", "inspection",
              "inspection_alert", "hide_while_timing", "confirm_delete", "decimal_sep", "int_unit"],
    "stackmat": ["stackmat_device", "stackmat_protocol", "stackmat_use_header", "stackmat_channel"],
    "scramble": ["scramble_font_family", "scramble_font_max", "scramble_font_min", "scramble_bold",
                 "scramble_align", "scramble_click", "preview_show", "preview_mode", "preview_size"],
    "stats": ["list_newest_first", "highlight_pb", "show_summary"],
    "appearance": ["theme", "colors", "bg_image", "bg_image_opacity", "bg_image_mode", "panel_opacity",
                   "corner_radius", "ui_font_family", "ui_font_size", "timer_font_family",
                   "timer_font_weight", "timer_seven_segment", "timer_size", "detail_font_size"],
    "puzzle": ["puzzle_colors"],
}


class Settings:
    """Dizionario di impostazioni con valori predefiniti e notifiche."""

    def __init__(self, path: str):
        self.path = path
        self.values = copy.deepcopy(DEFAULTS)
        self._listeners = []
        self.load()

    def load(self):
        if not os.path.exists(self.path):
            return
        try:
            with open(self.path, encoding="utf-8") as f:
                data = json.load(f)
        except Exception:
            return
        self.update_from(data, notify=False)

    def update_from(self, data: dict, notify: bool = True):
        for k, v in data.items():
            if k not in DEFAULTS:
                continue
            if isinstance(DEFAULTS[k], dict):
                merged = copy.deepcopy(DEFAULTS[k])
                if isinstance(v, dict):
                    merged.update({kk: vv for kk, vv in v.items() if kk in merged})
                self.values[k] = merged
            elif isinstance(DEFAULTS[k], bool):
                self.values[k] = bool(v)
            elif isinstance(DEFAULTS[k], (int, float)) and not isinstance(v, (int, float)):
                continue
            else:
                self.values[k] = v
        if notify:
            self._notify(set(data))

    def save(self):
        atomic_write_json(self.path, self.values)

    def __getitem__(self, key):
        return self.values[key]

    def get(self, key, default=None):
        return self.values.get(key, default)

    def set(self, key, value):
        if self.values.get(key) == value:
            return
        self.values[key] = copy.deepcopy(value)
        self._notify({key})

    def color(self, key: str) -> str:
        return self.values["colors"].get(key, THEMES["dark"].get(key, "#ff00ff"))

    def set_color(self, key: str, value: str):
        c = dict(self.values["colors"])
        c[key] = value
        self.set("colors", c)

    def puzzle_color(self, key: str) -> str:
        return self.values["puzzle_colors"].get(key, PUZZLE_COLOR_DEFAULTS.get(key, "#888888"))

    def apply_theme(self, name: str):
        theme = THEMES.get(name)
        if not theme:
            return
        self.values["theme"] = name
        self.values["colors"] = {k: v for k, v in theme.items() if k != "label"}
        self._notify({"theme", "colors"})

    def reset(self, section: str | None = None):
        keys = SECTIONS.get(section) if section else [k for k in DEFAULTS
                                                        if k not in ("window_geometry", "window_maximized",
                                                                     "splitter_left")]
        for k in keys:
            self.values[k] = copy.deepcopy(DEFAULTS[k])
        self._notify(set(keys))

    def add_listener(self, fn):
        self._listeners.append(fn)

    def _notify(self, keys: set):
        for fn in list(self._listeners):
            fn(keys)
