"""csTimer Pro - avvio dell'applicazione.

    py main.py
"""

import multiprocessing
import os
import subprocess
import sys


def use_project_venv():
    """Avvia l'app con le dipendenze della sua .venv, anche usando `py main.py`."""
    if getattr(sys, "frozen", False):
        return
    project_dir = os.path.dirname(os.path.abspath(__file__))
    python = os.path.join(project_dir, ".venv", "Scripts", "python.exe")
    if os.path.isfile(python) and os.path.normcase(os.path.abspath(sys.executable)) != os.path.normcase(python):
        raise SystemExit(subprocess.call([python, os.path.join(project_dir, "main.py"), *sys.argv[1:]]))


def main():
    from PyQt6.QtCore import Qt
    from PyQt6.QtWidgets import QApplication

    from cstimerpro import APP_NAME
    from cstimerpro.model import Store
    from cstimerpro.paths import data_file, settings_file
    from cstimerpro.settings import Settings
    from cstimerpro.ui.main_window import MainWindow

    QApplication.setHighDpiScaleFactorRoundingPolicy(Qt.HighDpiScaleFactorRoundingPolicy.PassThrough)
    app = QApplication(sys.argv)
    app.setApplicationName(APP_NAME)
    app.setOrganizationName("CsTimerPro")
    app.setStyle("Fusion")
    settings = Settings(settings_file())
    store = Store(data_file())
    win = MainWindow(settings, store)
    if settings["window_maximized"]:
        win.showMaximized()
    else:
        win.show()
    sys.exit(app.exec())


if __name__ == "__main__":
    use_project_venv()
    multiprocessing.freeze_support()
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    main()
