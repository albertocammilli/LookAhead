"""Impostazioni: i valori predefiniti che la nuova app incorpora e i dati d'oro della lettura.

Scrive due file:
- `lookahead/crates/la-core/assets/settings.json`: valori predefiniti, scelte ammesse, sezioni e
  temi dell'app Python (la nuova app parte da qui; cambia solo ciò che è elencato in `NEW`);
- `lookahead/golden/settings.json`: file di impostazioni buoni e rovinati con il risultato della
  lettura dell'app Python.
"""
import copy
import json
import os
import random
import tempfile

from .base import PROJECT, write

from cstimerpro import settings as S  # noqa: E402
from cstimerpro.orientation import COLORS  # noqa: E402

# valori predefiniti che la nuova app cambia apposta (`docs/STATO.md`, bug dell'app Python)
NEW = {"training_top": "yellow"}


def read(data):
    """Le impostazioni che l'app Python ricava da un file con questo contenuto."""
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "settings.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(data, f)
        return S.Settings(path).values


def asset():
    defaults = copy.deepcopy(S.DEFAULTS)
    defaults.update(NEW)
    themes = {name: {k: v for k, v in theme.items()} for name, theme in S.THEMES.items()}
    return {
        "defaults": defaults,
        "choices": {"large_view_mode": ["embedded", "window"], "improvement_ref": list(S.IMPROVEMENT_REFS),
                    "input_method": ["space", "manual"], "training_pick": list(S.TRAINING_PICKS),
                    "training_top": list(S.TRAINING_TOPS), "training_front": list(COLORS), "language": ["en", "it"]},
        "sections": S.SECTIONS,
        "migration_reset": list(S.MIGRATION_RESET),
        "window_state_keys": list(S.WINDOW_STATE_KEYS),
        "restart_keys": list(S.RESTART_KEYS),
        "average_range": [S.AVERAGE_MIN, S.AVERAGE_MAX],
        "pb_rank_limit": S.PB_RANK_LIMIT,
        "versions": {"settings_version": S.SETTINGS_VERSION, "defaults_version": S.DEFAULTS_VERSION, "training_orientation_version": 3},
        "themes": themes,
    }


def cases():
    rng = random.Random(9001)
    good = {"settings_version": S.SETTINGS_VERSION, "defaults_version": S.DEFAULTS_VERSION, "training_orientation_version": 3}
    inputs = [
        {},
        dict(good),
        dict(good, millis=True, inspection=True, hold_time=0.55, stop_key="space", timer_update="0.1", decimal_sep=",", language="it"),
        dict(good, stats_averages=[100, 5, 5, 3, 2, 1000000, "12", True, 12.9, 50]),
        dict(good, stats_averages="5,12"),
        dict(good, stats_averages=[]),
        dict(good, notify_kinds=["ao12", "single", "mo3", "ao5", "ao5", "boh", "ao2", 5, "mo100000", "ao100001"]),
        dict(good, notify_kinds="single", notify_rank_kinds=[]),
        dict(good, pb_rank_max=99), dict(good, pb_rank_max=0), dict(good, pb_rank_max=3.9), dict(good, pb_rank_max="4"),
        dict(good, pb_rank_max=True),
        dict(good, timer_update="inspection"),
        dict(good, input_method="stackmat", stackmat_auto=False),
        dict(good, input_method="manual"), dict(good, input_method="boh"),
        dict(good, large_view_mode="window"), dict(good, large_view_mode="boh"),
        dict(good, improvement_ref="week"), dict(good, improvement_ref="boh"),
        dict(good, training_pick="adaptive"), dict(good, training_pick="boh"),
        dict(good, training_top="white", training_front="red"), dict(good, training_top="yellow", training_front="white"),
        dict(good, training_top="green", training_front="green"), dict(good, training_top="boh", training_front="blue"),
        dict(good, training_front="viola"),
        dict(good, language="it"), dict(good, language="fr"), dict(good, language=5),
        dict(good, theme="light", colors={"bg": "#000000", "boh": "#111111", "accent": 5}),
        dict(good, colors="rosso"), dict(good, puzzle_colors={"cube_U": "#123456", "cube_X": "#000000"}),
        dict(good, millis=1, inspection="si", preview_show=0, chart_show=None),
        dict(good, hold_time="0.3"), dict(good, hold_time=True), dict(good, hold_time=1), dict(good, ui_scale=125.5),
        dict(good, dashboard_widgets=["goal", "streak"]), dict(good, dashboard_widgets=["goal", 5]), dict(good, dashboard_widgets="goal"),
        dict(good, chart_metrics=[]), dict(good, scramble_font_family=5), dict(good, bg_image=None),
        dict(good, sconosciuta=1, window_geometry="abc"),
        # versioni vecchie: migrazioni
        {"millis": True},
        {"settings_version": 1, "theme": "light", "colors": {"bg": "#ffffff"}, "panel_opacity": 10, "millis": True},
        {"settings_version": "2", "theme": "light"},
        {"settings_version": 2, "defaults_version": 1, "scramble_click": "none"},
        {"settings_version": 2, "defaults_version": 1, "scramble_click": "next"},
        {"settings_version": 2, "defaults_version": 2, "scramble_click": "none"},
        {"settings_version": 2, "training_orientation_version": 2, "training_top": "yellow", "training_front": "red"},
        {"settings_version": 2, "training_orientation_version": 3, "training_top": "yellow", "training_front": "red"},
        {"settings_version": 2, "training_orientation_version": True, "training_top": "yellow"},
        {"settings_version": 2, "notify_single": False, "notify_ao5": True},
        {"settings_version": 2, "notify_ao12": False, "notify_kinds": ["ao100"]},
    ]
    keys = list(S.DEFAULTS)
    junk = [None, True, False, 0, 1, -3, 2.5, "", "boh", "it", "space", [], [1, 2], ["a"], {}, {"bg": "#fff"}, 12345678901234567890]
    for _ in range(60):
        data = dict(good) if rng.random() < 0.7 else {}
        for k in rng.sample(keys, rng.randrange(1, 12)):
            data[k] = copy.deepcopy(rng.choice(junk))
        inputs.append(data)
    out = []
    for data in inputs:
        text = json.dumps(data)
        out.append({"input": text, "values": read(json.loads(text))})
    # file che non sono un oggetto: restano i valori predefiniti
    for text in ("[]", "5", '"ciao"', "null"):
        out.append({"input": text, "values": read(json.loads(text))})
    return out


def export():
    path = os.path.join(PROJECT, "lookahead", "crates", "la-core", "assets", "settings.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(asset(), f, ensure_ascii=False, indent=1)
        f.write("\n")
    print(f"assets/settings.json: {os.path.getsize(path) / 1024:.0f} KB")
    # il tema del primo avvio segue Windows: per i dati d'oro vale sempre quello scuro
    S.windows_prefers_light = lambda: False
    write("settings.json", {"new_defaults": NEW, "python_defaults": S.DEFAULTS, "cases": cases(),
                            "averages": [[v, S.clean_averages(v)] for v in ([5, 12], [12, 5, 5], [2, 3, 100000, 100001], "5", None, [True, 5.9, "7"], [])],
                            "kinds": [[v, S.clean_kinds(v)] for v in (["ao5", "single"], ["mo3", "ao12", "ao5", "single", "ao5"], "single", None,
                                                                      ["ao2", "ao3", "aox", "mo", "single ", 5], [])]})
