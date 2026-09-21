"""csTimer Pro - avvio dell'applicazione.

    python main.py
"""

import multiprocessing
import os
import sys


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
    multiprocessing.freeze_support()
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    main()
