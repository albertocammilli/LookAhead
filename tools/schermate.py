"""Schermate dell'interfaccia reale di Look Ahead, su una copia dei dati.

    python shots.py <cartella progetto> <APPDATA copiata> <cartella uscita>
"""
import os
import sys
import time
import traceback


def main(project, appdata, out):
    os.environ["APPDATA"] = appdata
    os.environ["CSTIMERPRO_ANIMATIONS"] = "0"
    sys.path.insert(0, project)
    sys.path.insert(0, os.path.join(project, "tests"))
    os.makedirs(out, exist_ok=True)

    from unittest.mock import patch
    from PyQt6.QtCore import Qt
    from PyQt6.QtWidgets import QApplication

    app = QApplication([])
    app.setStyle("Fusion")
    from cstimerpro.i18n import init_language, language
    from cstimerpro.paths import data_file, settings_file
    init_language(settings_file())
    print("lingua", language(), flush=True)
    from test_ui_speed import FakeStackmat
    patch("cstimerpro.ui.main_window.StackmatInput", FakeStackmat).start()
    from cstimerpro.model import Store
    from cstimerpro.settings import Settings
    from cstimerpro.ui.main_window import MainWindow
    from cstimerpro.ui.modes import MODE_COMP, MODE_NORMAL, MODE_TRAINING

    settings = Settings(settings_file())
    store = Store(data_file())
    win = MainWindow(settings, store)
    win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
    win.resize(1600, 900)
    win.show()

    def pump(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            app.processEvents()
            time.sleep(0.01)

    def shot(name, widget=None):
        pump(0.6)
        (widget or win).grab().save(os.path.join(out, name + ".png"))
        print("ok", name, flush=True)

    def step(name, fn):
        try:
            fn()
        except Exception:
            print("ERRORE", name, flush=True)
            traceback.print_exc()

    pump(6.0)                                   # scramble e statistiche
    shot("01-timer")

    def narrow():
        win.resize(1000, 640)
        shot("02-timer-finestra-minima")
        win.resize(1600, 900)
        pump(0.5)
    step("narrow", narrow)

    def focus():
        win.toggle_focus()
        shot("03-concentrazione")
        win.toggle_focus()
    step("focus", focus)

    def training():
        win._switch_mode(MODE_TRAINING)
        pump(3.0)
        shot("04-algorithm-trainer")
        win._switch_mode(MODE_NORMAL)
        pump(1.0)
    step("training", training)

    def comp():
        win._switch_mode(MODE_COMP)
        shot("05-gara")
        win._switch_mode(MODE_NORMAL)
        pump(1.0)
    step("comp", comp)

    def prefs():
        from cstimerpro.ui.settings_dialog import SettingsDialog
        dlg = SettingsDialog(win)
        dlg.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
        dlg.show()
        for page in ("timer", "preview", "stats", "modes"):
            dlg.show_page(page)
            shot("06-impostazioni-" + page, dlg)
        dlg.hide()
    step("prefs", prefs)

    def profile():
        settings.set("large_view_mode", "embedded")
        pump(0.3)
        for page in ("summary", "records", "trend", "activity"):
            win.open_profile(page)
            pump(3.0)
            shot("07-profilo-" + page)
        win._return_to_timer()
        pump(0.5)
    step("profile", profile)

    def chart():
        win.open_chart()
        pump(2.0)
        shot("08-grafico")
        win._return_to_timer()
    step("chart", chart)

    try:
        win.stackmat.shutdown()
        win.scrambles.shutdown()
    except Exception:
        pass
    os._exit(0)                                 # niente salvataggi né riavvii: è una copia


if __name__ == "__main__":
    main(*sys.argv[1:4])
