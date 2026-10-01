"""Look Ahead - avvio dell'applicazione.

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
    from PyQt6.QtCore import Qt, QLocale, QTranslator, QLibraryInfo
    from PyQt6.QtWidgets import QApplication

    from cstimerpro import APP_NAME
    from cstimerpro.i18n import init_language, language, qt_locale_name
    from cstimerpro.paths import settings_file
    init_language(settings_file())
    QLocale.setDefault(QLocale(qt_locale_name()))
    from cstimerpro.model import Store
    from cstimerpro.paths import data_file, settings_file
    from cstimerpro.settings import Settings, read_ui_scale
    from cstimerpro.ui.main_window import READY_FLAG, MainWindow

    # avviata da un'istanza precedente (riavvio per scala o lingua): al primo disegno crea
    # questo file e la vecchia finestra si chiude
    ready = next((a[len(READY_FLAG):] for a in sys.argv if a.startswith(READY_FLAG)), "")
    sys.argv = [a for a in sys.argv if not a.startswith(READY_FLAG)]

    # scala dell'interfaccia (Impostazioni > Scala e testo): Qt la legge solo alla
    # creazione della QApplication, per questo cambiarla richiede un riavvio
    scale = read_ui_scale(settings_file())
    if scale != 100:
        os.environ["QT_SCALE_FACTOR"] = f"{scale / 100:g}"
    else:
        os.environ.pop("QT_SCALE_FACTOR", None)
    QApplication.setHighDpiScaleFactorRoundingPolicy(Qt.HighDpiScaleFactorRoundingPolicy.PassThrough)
    app = QApplication(sys.argv)
    app.setApplicationName(APP_NAME)
    app.setOrganizationName("LookAhead")
    app.setStyle("Fusion")
    qt_translator = QTranslator(app)
    qt_translator.load("qtbase_" + language(), QLibraryInfo.path(QLibraryInfo.LibraryPath.TranslationsPath))
    app.installTranslator(qt_translator)
    settings = Settings(settings_file())
    store = Store(data_file())
    win = MainWindow(settings, store)
    win.ready_file = ready
    win.offer_onboarding = True             # benvenuto del primo avvio (senza solve)
    # niente rettangolo bianco all'avvio: la finestra compare già disegnata (la geometria
    # salvata ricorda anche se era ingrandita)
    win.show_when_painted(win.show)
    sys.exit(app.exec())


if __name__ == "__main__":
    use_project_venv()
    multiprocessing.freeze_support()
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    main()
