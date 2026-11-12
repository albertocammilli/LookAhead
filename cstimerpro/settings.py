"""Impostazioni: valori predefiniti, temi e persistenza."""

from __future__ import annotations

from cstimerpro.i18n import tr

import copy
import json
import math
import os
import sys

from .model import atomic_write_json
from .orientation import COLORS, fronts

# -- temi ------------------------------------------------------------------------------
# Ogni tema ha dei colori (chiavi comuni) più alcune opzioni: sfondo sfumato con
# bagliori (glow1/glow2) e opacità dei pannelli "vetro".
THEME_OPTIONS = ("label", "gradient", "panel_opacity")
THEMES: dict[str, dict] = {
    "dark": {
        "label": tr('Scuro premium'), "gradient": True, "panel_opacity": 62,
        "bg": "#0b0d12", "glow1": "#4f6bff", "glow2": "#9b4dff",
        "panel": "#161a23", "panel_border": "#2a3142", "panel_alt": "#1c212c",
        "text": "#eef1f7", "text_muted": "#8a93a7", "accent": "#6c8cff", "accent2": "#a66bff",
        "button": "#1d222d", "button_hover": "#272e3c", "button_text": "#e3e7f0",
        "input_bg": "#10131a", "input_border": "#2a3142", "input_text": "#eef1f7",
        "selection": "#2b3766", "pb": "#ffb547",
        "timer_idle": "#f4f6fb", "timer_hold": "#ff5470", "timer_ready": "#34e89e",
        "timer_running": "#f4f6fb", "timer_inspect": "#ffb547", "timer_inspect_late": "#ff5470",
    },
    "graphite": {
        "label": tr('Grafite'), "gradient": True, "panel_opacity": 55,
        "bg": "#0e0f11", "glow1": "#3a3f4b", "glow2": "#2a6b73",
        "panel": "#18191c", "panel_border": "#2c2e33", "panel_alt": "#1e2024",
        "text": "#ececef", "text_muted": "#8d9099", "accent": "#d9dbe1", "accent2": "#8f98ab",
        "button": "#1f2125", "button_hover": "#2a2d33", "button_text": "#e3e4e8",
        "input_bg": "#121316", "input_border": "#2c2e33", "input_text": "#ececef",
        "selection": "#34373e", "pb": "#f2c14e",
        "timer_idle": "#f5f5f7", "timer_hold": "#ff5a5f", "timer_ready": "#3ddc97",
        "timer_running": "#f5f5f7", "timer_inspect": "#f2c14e", "timer_inspect_late": "#ff5a5f",
    },
    "light": {
        "label": tr('Chiaro'), "gradient": True, "panel_opacity": 72,
        "bg": "#eef1f7", "glow1": "#8fa6ff", "glow2": "#e3a6ff",
        "panel": "#ffffff", "panel_border": "#d8deea", "panel_alt": "#f4f6fb",
        "text": "#171b26", "text_muted": "#687086", "accent": "#4a6cff", "accent2": "#9354ff",
        "button": "#ffffff", "button_hover": "#eef1f8", "button_text": "#171b26",
        "input_bg": "#ffffff", "input_border": "#d3d9e6", "input_text": "#171b26",
        "selection": "#d9e1ff", "pb": "#d97706",
        "timer_idle": "#171b26", "timer_hold": "#e5484d", "timer_ready": "#12a150",
        "timer_running": "#171b26", "timer_inspect": "#d97706", "timer_inspect_late": "#e5484d",
    },
    "midnight": {
        "label": tr('Blu notte'), "gradient": True, "panel_opacity": 60,
        "bg": "#060b18", "glow1": "#1f7bff", "glow2": "#00c2c7",
        "panel": "#0f1830", "panel_border": "#20315a", "panel_alt": "#132040",
        "text": "#e3ecff", "text_muted": "#7f93bd", "accent": "#3aa0ff", "accent2": "#22d3c5",
        "button": "#132040", "button_hover": "#1b2c55", "button_text": "#e3ecff",
        "input_bg": "#0a1224", "input_border": "#22345e", "input_text": "#e3ecff",
        "selection": "#1c4476", "pb": "#ffc857",
        "timer_idle": "#eef4ff", "timer_hold": "#ff5c7a", "timer_ready": "#3ff08b",
        "timer_running": "#eef4ff", "timer_inspect": "#ffc857", "timer_inspect_late": "#ff5c7a",
    },
    "cstimer": {
        "label": tr('csTimer classico'), "gradient": False, "panel_opacity": 100,
        "bg": "#eeffcc", "glow1": "#eeffcc", "glow2": "#eeffcc",
        "panel": "#ffdddd", "panel_border": "#e6b8b8", "panel_alt": "#ffe8e8",
        "text": "#000000", "text_muted": "#555555", "accent": "#0000ff", "accent2": "#3a3aff",
        "button": "#ffdddd", "button_hover": "#ffc4c4", "button_text": "#000000",
        "input_bg": "#ffffff", "input_border": "#d0a0a0", "input_text": "#000000",
        "selection": "#ffbbbb", "pb": "#e65c00",
        "timer_idle": "#000000", "timer_hold": "#ff0000", "timer_ready": "#00bb00",
        "timer_running": "#000000", "timer_inspect": "#e08a00", "timer_inspect_late": "#ff0000",
    },
}
COLOR_LABELS = {
    "bg": tr('Sfondo finestra'), "glow1": tr('Bagliore dello sfondo 1'), "glow2": tr('Bagliore dello sfondo 2'),
    "panel": tr('Sfondo pannelli'), "panel_border": tr('Bordo pannelli'),
    "panel_alt": tr('Caselle secondarie'), "text": tr('Testo'), "text_muted": tr('Testo secondario'),
    "accent": tr('Accento (inizio sfumatura)'), "accent2": tr('Accento (fine sfumatura)'),
    "button": tr('Pulsanti'), "button_hover": tr('Pulsanti (hover)'),
    "button_text": tr('Testo pulsanti'), "input_bg": tr('Caselle di testo'), "input_border": tr('Bordo caselle'),
    "input_text": tr('Testo caselle'), "selection": tr('Selezione'), "pb": tr('Record personali (PB)'),
    "timer_idle": tr('Timer: a riposo'), "timer_hold": tr('Timer: tasto premuto (non pronto)'),
    "timer_ready": tr('Timer: pronto'), "timer_running": tr('Timer: in corsa'),
    "timer_inspect": tr('Timer: ispezione'), "timer_inspect_late": tr('Timer: ispezione oltre 15 s'),
}


def theme_colors(name: str) -> dict:
    t = THEMES.get(name, THEMES["dark"])
    return {k: v for k, v in t.items() if k not in THEME_OPTIONS}


PUZZLE_COLOR_DEFAULTS = {
    # cubi e Skewb: bianco sopra, verde davanti (reg. 4d1, 4d5)
    "cube_U": "#ffffff", "cube_R": "#e3262f", "cube_F": "#1ab24b",
    "cube_D": "#ffd500", "cube_L": "#ff8a00", "cube_B": "#1f5fd6",
    "skewb_U": "#ffffff", "skewb_R": "#e3262f", "skewb_F": "#1ab24b",
    "skewb_D": "#ffd500", "skewb_L": "#ff8a00", "skewb_B": "#1f5fd6",
    # Pyraminx: verde davanti, giallo sotto (reg. 4d2), rosso a sinistra, blu a destra
    "pyra_F": "#1ab24b", "pyra_L": "#e3262f", "pyra_R": "#1f5fd6", "pyra_D": "#ffd500",
    # Megaminx: schema di TNoodle (bianco sopra, verde davanti)
    "minx_U": "#ffffff", "minx_F": "#138a36", "minx_R": "#e3262f", "minx_L": "#8a1aff",
    "minx_BL": "#ffd500", "minx_BR": "#1f3fd6", "minx_D": "#9a9a9a", "minx_DR": "#fff3b0",
    "minx_DL": "#88ddff", "minx_DBR": "#ff99ff", "minx_DBL": "#ff8433", "minx_B": "#7ee000",
    # Clock: le due facce (i quadranti hanno il colore dell'altra faccia)
    "clock_front": "#113366", "clock_back": "#ccddee",
    "puzzle_body": "#111111",
}
MINX_FACES = ("U", "BL", "BR", "R", "F", "L", "D", "DR", "DBR", "B", "DBL", "DL")   # ordine di TNoodle
PUZZLE_COLOR_LABELS = {
    "cube_U": tr('Cubo U (sopra)'), "cube_R": tr('Cubo R (destra)'), "cube_F": tr('Cubo F (davanti)'),
    "cube_D": tr('Cubo D (sotto)'), "cube_L": tr('Cubo L (sinistra)'), "cube_B": tr('Cubo B (dietro)'),
    "skewb_U": "Skewb U", "skewb_R": "Skewb R", "skewb_F": "Skewb F",
    "skewb_D": "Skewb D", "skewb_L": "Skewb L", "skewb_B": "Skewb B",
    "pyra_F": tr('Pyraminx F (davanti)'), "pyra_L": tr('Pyraminx L (sinistra)'),
    "pyra_R": tr('Pyraminx R (destra)'), "pyra_D": tr('Pyraminx D (sotto)'),
    **{f"minx_{f}": f"Megaminx {f}" for f in MINX_FACES},
    "clock_front": tr('Clock: fronte'), "clock_back": tr('Clock: retro'),
    "puzzle_body": tr('Plastica del puzzle'),
}

# medie della tabella delle statistiche (aoN); si possono togliere e aggiungerne altre
DEFAULT_AVERAGES = (5, 12, 25, 50, 100, 1000)
AVERAGE_MIN, AVERAGE_MAX = 3, 100000
# ingrandimenti proposti per l'interfaccia (%)
UI_SCALES = (50, 60, 75, 90, 100, 110, 125, 150, 175, 200)
# classifica dei PB (PB2, PB3...): fino a che posizione, al massimo
PB_RANK_LIMIT = 20
# allenamento dei casi: come si sceglie il prossimo caso
TRAINING_PICKS = {
    "deck": tr('Tutti prima di ripetere (come un mazzo di carte)'),
    "random": tr('Casuale tra i casi scelti'),
    "real": tr('Con la probabilità reale (i casi rari escono meno)'),
    "adaptive": tr('Adattiva (più spesso i casi in cui sei più lento)'),
}
# come si tiene il cubo per applicare lo scramble di un caso
TRAINING_TOPS = COLORS
# riferimento del riquadro "Rispetto al solito": (etichetta breve, descrizione)
IMPROVEMENT_REFS = {
    "prev_day": (tr('giorno precedente'), tr("l'ultimo giorno con solve prima di oggi")),
    "week": (tr('ultimi 7 giorni'), tr('i 7 giorni prima di oggi')),
    "month": (tr('ultimi 30 giorni'), tr('i 30 giorni prima di oggi')),
    "year": (tr('ultimi 12 mesi'), tr('i 365 giorni prima di oggi')),
    "all": (tr('sempre'), tr('tutte le solve prima di oggi')),
}

DEFAULTS: dict = {
    # spazio personale e animazioni
    "dashboard_show": True,
    "dashboard_widgets": ["streak", "improvement", "activity", "goal"],
    "improvement_ref": "month",       # confronto della media di oggi: prev_day | week | month | year | all
    "streak_animation": True,
    "preview_spin": True,
    "preview_spin_speed": 6,
    "notify_records": True,
    "notify_session_only": False,
    "notify_goals": True,
    "notify_kinds": ["single", "ao5", "ao12"],   # record da notificare: singolo, mo3, aoN
    # PB2, PB3... (fino a pb_rank_max) solo per questi: per le medie lunghe basta il PB
    "notify_rank_kinds": ["single", "mo3", "ao5", "ao12"],
    "notify_ever": True,              # PB di sempre (o della sessione, con notify_session_only)
    "pb_rank_max": 5,                 # classifica PB, PB2... PBn: notifiche ed etichette nella lista
    "notify_day": True,
    "notify_week": True,
    "notify_month": True,
    "notification_seconds": 5,
    # timer
    "input_method": "space",          # space (Timer: barra, o Stackmat se collegato) | manual
    "hold_time": 0.3,                 # s di pressione prima del "pronto"
    "stop_key": "any",                # any | space
    "timer_update": "realtime",       # realtime | 0.1 | seconds | solve (la scritta "solve") | none
    "millis": False,
    "inspection": False,
    "inspection_alert": "beep",       # none | visual | beep | voice
    "hide_while_timing": True,
    "decimal_sep": ".",
    "int_unit": "cs",                 # cs | s | ms (numero intero in inserimento manuale)
    "pct_decimals": False,            # percentuali con due decimali (altrimenti nessuno)
    # allenamento dei casi: ordine di estrazione (deck = tutti prima di ripetere)
    "training_pick": "deck",          # deck | random | real | adaptive
    "training_top": "white",          # colori con cui si tiene il cubo: lo strato del caso è sopra
    "training_front": "green",
    "training_orientation_version": 3,
    "language": "en",
    # stackmat
    "stackmat_auto": True,            # ascolta il microfono e usa lo Stackmat appena collegato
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
    "scramble_click": "copy",         # none | copy | next
    "preview_show": True,
    "preview_mode": "3d",             # 2d | 3d
    "preview_size": 100,              # % rispetto alla dimensione automatica
    "preview_arrows": True,           # frecce direzionali: girano l'anteprima 3D di una faccia
    "preview_arrow_ms": 350,          # durata dell'animazione (sine out)
    "preview_arrow_pause": 3.0,       # s di pausa della rotazione automatica dopo una freccia
    "preview_reset_after_solve": True,  # dopo ogni solve torna alla vista iniziale con un giro morbido
    # statistiche / lista
    "list_newest_first": True,
    "sessions_filter_event": False,
    "highlight_pb": True,
    "show_summary": True,
    "stats_averages": list(DEFAULT_AVERAGES),   # aoN nella tabella (singolo e mo3 ci sono sempre)
    "chart_show": True,               # grafico dell'andamento sotto la lista dei tempi
    "chart_trend": True,              # linea di tendenza nei grafici della sessione
    "chart_metrics": ["single", "ao5", "ao12"],
    "large_view_mode": "embedded",    # embedded | window (grafico grande e Profilo)
    # aspetto
    "theme": "dark",
    "colors": theme_colors("dark"),
    "bg_gradient": True,              # sfondo sfumato con bagliori
    "bg_glow": 100,                   # intensità dei bagliori (%)
    "bg_image": "",
    "bg_image_opacity": 35,
    "bg_image_mode": "cover",         # cover | contain | stretch | tile | center
    "panel_opacity": 62,
    "corner_radius": 16,
    "animations": True,               # transizioni di pulsanti, pagine, grafici e finestre (mai durante la solve)
    "animation_speed": 100,           # % della durata: 70 rapide, 100 normali, 140 lente
    "startup_animation": True,        # logo all'avvio che vola nell'intestazione (ui/intro.py)
    "timer_glow": True,              # alone colorato sul tempo (pronto, ispezione...)
    "ui_scale": 100,                  # % di ingrandimento di tutta l'interfaccia (si applica all'avvio)
    "ui_font_family": "Segoe UI Variable Text",
    "ui_font_size": 10,
    "timer_font_family": "Segoe UI Variable Display",
    "timer_font_weight": 600,
    "timer_seven_segment": False,
    "timer_size": 100,                # % della dimensione automatica
    "detail_font_size": 10,
    "puzzle_colors": dict(PUZZLE_COLOR_DEFAULTS),
    # stato interfaccia
    "settings_version": 2,              # = SETTINGS_VERSION
    "defaults_version": 2,              # = DEFAULTS_VERSION (valori predefiniti cambiati nel tempo)
    "focus_mode": False,               # modalità concentrazione: solo scramble e tempo
    "onboarding_done": False,          # benvenuto del primo avvio già visto
    "sidebar_width": 320,
    "detail_width": 340,
    "window_geometry": "",              # comprende anche lo stato ingrandito
}

# chiavi di ogni pagina delle impostazioni (per "Ripristina questa sezione"); "colors.x" è
# un solo colore, che torna quello del tema attuale
_TIMER_COLORS = ["colors." + k for k in ("timer_idle", "timer_hold", "timer_ready", "timer_running",
                                         "timer_inspect", "timer_inspect_late")]
SECTIONS = {
    "language": ["language"],
    "timer": ["input_method", "hold_time", "stop_key", "inspection", "inspection_alert", "timer_update",
              "hide_while_timing"],
    "format": ["millis", "decimal_sep", "int_unit", "pct_decimals"],
    "modes": ["training_pick", "training_top", "training_front"],
    "stackmat": ["stackmat_auto", "stackmat_device", "stackmat_protocol", "stackmat_use_header",
                 "stackmat_channel"],
    "scramble": ["scramble_font_family", "scramble_font_max", "scramble_font_min", "scramble_bold",
                 "scramble_align", "scramble_click"],
    "preview": ["preview_show", "preview_mode", "preview_size", "preview_spin", "preview_spin_speed",
                "preview_arrows", "preview_arrow_ms", "preview_arrow_pause", "preview_reset_after_solve",
                "puzzle_colors"],
    "stats": ["sessions_filter_event", "list_newest_first", "highlight_pb", "show_summary", "stats_averages", "chart_show",
              "chart_trend", "chart_metrics", "large_view_mode"],
    "personal": ["dashboard_show", "dashboard_widgets", "improvement_ref", "streak_animation"],
    "notify": ["notify_records", "notify_session_only", "notify_kinds", "notify_ever", "pb_rank_max", "notify_rank_kinds", "notify_day",
               "notify_week", "notify_month", "notify_goals", "notification_seconds"],
    "theme": ["theme", "colors", "bg_gradient", "panel_opacity"],
    "background": ["bg_gradient", "bg_glow", "bg_image", "bg_image_opacity", "bg_image_mode", "panel_opacity",
                   "corner_radius", "animations", "animation_speed", "startup_animation", "colors.bg", "colors.glow1", "colors.glow2"],
    "display": ["timer_font_family", "timer_font_weight", "timer_seven_segment", "timer_size", "timer_glow",
                *_TIMER_COLORS],
    "scale": ["ui_scale", "ui_font_family", "ui_font_size", "detail_font_size"],
}


SETTINGS_VERSION = 2
# 2: clic sullo scramble = copia (prima non faceva nulla)
DEFAULTS_VERSION = 2
MIGRATION_RESET = ("theme", "colors", "panel_opacity", "corner_radius", "ui_font_family",
                   "timer_font_family", "timer_font_weight", "preview_size", "preview_mode",
                   "window_geometry", "settings_version")
# stato della finestra: "Ripristina tutto" non lo tocca
WINDOW_STATE_KEYS = ("window_geometry", "sidebar_width", "detail_width", "settings_version", "defaults_version",
                     "focus_mode", "onboarding_done")
# valori che valgono solo dal riavvio: "Ripristina tutto" non li tocca (si cambiano dalla loro pagina)
RESTART_KEYS = ("language", "ui_scale")


def clean_averages(value) -> list[int] | None:
    """Lista di medie (aoN) valida, senza doppioni e in ordine; None se non è una lista."""
    if not isinstance(value, (list, tuple)):
        return None
    out = set()
    for n in value:
        if isinstance(n, bool) or not isinstance(n, (int, float)):
            continue
        n = int(n)
        if AVERAGE_MIN <= n <= AVERAGE_MAX:
            out.add(n)
    return sorted(out)


def clean_kinds(value) -> list[str] | None:
    """Tipi di record validi ("single", "moN", "aoN"), senza doppioni, nell'ordine della tabella."""
    if not isinstance(value, (list, tuple)):
        return None
    out = []
    for k in value:
        if not isinstance(k, str) or k in out:
            continue
        if k == "single" or (k[:2] in ("ao", "mo") and k[2:].isdigit()
                             and AVERAGE_MIN <= int(k[2:]) <= AVERAGE_MAX):
            out.append(k)
    return sorted(out, key=lambda k: (k != "single", k[:2] != "mo", int(k[2:]) if k != "single" else 0))


def _version(data: dict, key: str, default: int = 1) -> int:
    """Numero di versione salvato; `default` se manca o non è un intero."""
    v = data.get(key, default)
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v):
        return default
    return int(v)


def _same_type(value, default) -> bool:
    """`value` ha il tipo del valore predefinito? Le liste anche negli elementi (se le
    predefinite ne hanno), i numeri finiti e mai booleani."""
    if isinstance(default, bool):
        return True                     # si converte con bool()
    if isinstance(default, (int, float)):
        return not isinstance(value, bool) and isinstance(value, (int, float)) and math.isfinite(value)
    if isinstance(default, list):
        kinds = {type(x) for x in default}
        return isinstance(value, list) and all(type(x) in kinds for x in value) if kinds else isinstance(value, list)
    return isinstance(value, type(default))


def windows_prefers_light() -> bool:
    """Windows usa il tema chiaro per le app? (Impostazioni > Personalizzazione > Colori)"""
    if sys.platform != "win32":
        return False
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as key:
            return bool(winreg.QueryValueEx(key, "AppsUseLightTheme")[0])
    except OSError:
        return False


def read_ui_scale(path: str) -> int:
    """Scala dell'interfaccia salvata (%), letta prima di creare la QApplication."""
    try:
        with open(path, encoding="utf-8") as f:
            value = json.load(f).get("ui_scale", DEFAULTS["ui_scale"])
    except (OSError, ValueError, AttributeError):
        return DEFAULTS["ui_scale"]
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return DEFAULTS["ui_scale"]
    return int(min(max(value, 50), 300))


class Settings:
    """Dizionario di impostazioni con valori predefiniti e notifiche."""

    def __init__(self, path: str):
        self.path = path
        self.values = copy.deepcopy(DEFAULTS)
        self._listeners = []
        self.load()

    def load(self):
        if not os.path.exists(self.path):
            # primissimo avvio: il tema segue quello di Windows (poi resta quello scelto)
            if windows_prefers_light():
                self._set_theme("light")
            return
        try:
            with open(self.path, encoding="utf-8") as f:
                data = json.load(f)
        except Exception:
            return
        if not isinstance(data, dict):
            return                      # file rovinato: restano i valori predefiniti
        if data.get("input_method") == "stackmat":
            # barra e Stackmat sono un solo metodo, "Timer", che rileva lo Stackmat da solo
            data["input_method"] = "space"
            data["stackmat_auto"] = True
        if _version(data, "training_orientation_version") < 3:
            # nuovo predefinito (bianco sopra, verde davanti), una volta sola: poi resta la scelta fatta
            data.update(training_top="white", training_front="green", training_orientation_version=3)
        if "notify_kinds" not in data and any(f"notify_{k}" in data for k in ("single", "ao5", "ao12")):
            # prima c'erano solo tre caselle: singolo, ao5, ao12
            data["notify_kinds"] = [k for k in ("single", "ao5", "ao12") if data.get(f"notify_{k}", True)]
        if _version(data, "defaults_version") < 2 and data.get("scramble_click", "none") == "none":
            data["scramble_click"] = "copy"
        data["defaults_version"] = DEFAULTS_VERSION
        if _version(data, "settings_version") < SETTINGS_VERSION:
            # nuovo aspetto grafico: i vecchi valori estetici vengono sostituiti
            for k in MIGRATION_RESET:
                data.pop(k, None)
        self.update_from(data, notify=False)
        self.values["settings_version"] = SETTINGS_VERSION

    def update_from(self, data: dict, notify: bool = True):
        if not isinstance(data, dict):
            return
        for k, v in data.items():
            if k not in DEFAULTS or (isinstance(DEFAULTS[k], str) and not isinstance(v, str)):
                continue
            if k == "large_view_mode" and v not in ("embedded", "window"):
                continue
            if k == "improvement_ref" and v not in IMPROVEMENT_REFS:
                continue
            if k == "input_method" and v not in ("space", "manual"):
                continue
            if k == "training_pick" and v not in TRAINING_PICKS:
                continue
            if k == "training_top" and v not in TRAINING_TOPS:
                continue
            if k == "training_front" and v not in COLORS:
                continue
            if k == "language" and v not in ("en", "it"):
                continue
            if k == "pb_rank_max":
                if isinstance(v, bool) or not isinstance(v, (int, float)):
                    continue
                v = int(min(max(v, 1), PB_RANK_LIMIT))
            if k == "timer_update" and v == "inspection":
                v = "solve"                 # prima mostrava "In corso"
            if k == "stats_averages":
                v = clean_averages(v)
                if v is None:
                    continue
            if k in ("notify_kinds", "notify_rank_kinds"):
                v = clean_kinds(v)
                if v is None:
                    continue
            if isinstance(DEFAULTS[k], dict):
                merged = copy.deepcopy(DEFAULTS[k])
                if isinstance(v, dict):
                    merged.update({kk: vv for kk, vv in v.items() if kk in merged and _same_type(vv, merged[kk])})
                self.values[k] = merged
            elif isinstance(DEFAULTS[k], bool):
                self.values[k] = bool(v)
            elif not _same_type(v, DEFAULTS[k]):
                continue
            else:
                self.values[k] = copy.deepcopy(v)
        if self.values["training_front"] not in fronts(self.values["training_top"]):
            self.values["training_front"] = fronts(self.values["training_top"])[0]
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

    def puzzle_face_colors(self, kind: str) -> list[str]:
        """Colori delle facce nell'ordine del modello (`puzzles`): URFDLB per cubi, Skewb e
        Square-1, FLRD per il Pyraminx, le 12 facce di TNoodle per il Megaminx, fronte e retro
        per il Clock."""
        if kind == "pyraminx":
            return [self.puzzle_color(f"pyra_{f}") for f in "FLRD"]
        if kind == "megaminx":
            return [self.puzzle_color(f"minx_{f}") for f in MINX_FACES]
        if kind == "clock":
            return [self.puzzle_color("clock_front"), self.puzzle_color("clock_back")]
        if kind == "sq1":
            # come TNoodle: il cubo girato con x2 y (giallo sopra, rosso davanti, verde a destra)
            return [self.puzzle_color(f"cube_{f}") for f in "DFRUBL"]
        prefix = "skewb" if kind == "skewb" else "cube"
        return [self.puzzle_color(f"{prefix}_{f}") for f in "URFDLB"]

    def icon_colors(self) -> dict:
        """Colori delle icone degli eventi (facce del cubo e faccia davanti del Pyraminx)."""
        d = {f: self.puzzle_color(f"cube_{f}") for f in "URFDLB"}
        d["pyraF"] = self.puzzle_color("pyra_F")
        return d

    def apply_theme(self, name: str):
        if name in THEMES:
            self._set_theme(name)
            self._notify({"theme", "colors", "bg_gradient", "panel_opacity"})

    def _set_theme(self, name: str):
        theme = THEMES[name]
        self.values["theme"] = name
        self.values["colors"] = theme_colors(name)
        self.values["bg_gradient"] = bool(theme.get("gradient", True))
        self.values["panel_opacity"] = int(theme.get("panel_opacity", 62))

    def reset(self, section: str | None = None):
        keys = SECTIONS.get(section) if section else [k for k in DEFAULTS
                                                       if k not in WINDOW_STATE_KEYS and k not in RESTART_KEYS]
        changed = set()
        for k in keys:
            if not k.startswith("colors."):
                self.values[k] = copy.deepcopy(DEFAULTS[k])
                changed.add(k)
        singles = [k.split(".", 1)[1] for k in keys if k.startswith("colors.")]
        if singles and "colors" not in changed:
            theme = theme_colors(self.values["theme"])
            colors = dict(self.values["colors"])
            colors.update({k: theme[k] for k in singles if k in theme})
            self.values["colors"] = colors
            changed.add("colors")
        self._notify(changed)

    def add_listener(self, fn):
        self._listeners.append(fn)

    def _notify(self, keys: set):
        for fn in list(self._listeners):
            fn(keys)
