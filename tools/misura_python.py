"""Misure di riferimento dell'app Python, da confrontare con la riscrittura in Rust.

    .venv\\Scripts\\python.exe tools\\misura_python.py <APPDATA copiata>

Usa una copia dei dati (mai quelli veri): avvia l'app alcune volte, la chiude a forza e
aggiunge solve di prova. Misura l'avvio fino al primo disegno, la memoria a riposo di tutti i
processi dell'app e il tempo che passa tra una solve e l'interfaccia aggiornata.
"""
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time

PROJECT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RUNS = 4                                        # la prima scalda la cache del disco: non conta


def tree_memory_mb(pid: int) -> tuple[float, int]:
    """Working set di un processo e di tutti i suoi discendenti, in MB, e quanti sono."""
    script = ("Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, "
              "WorkingSetSize | ConvertTo-Json -Compress")
    out = subprocess.run(["powershell", "-NoProfile", "-Command", script],
                         capture_output=True, text=True, check=True).stdout
    rows = json.loads(out)
    children: dict[int, list[int]] = {}
    size = {}
    for r in rows:
        children.setdefault(r["ParentProcessId"], []).append(r["ProcessId"])
        size[r["ProcessId"]] = r["WorkingSetSize"] or 0
    todo, seen = [pid], set()
    while todo:
        p = todo.pop()
        if p in seen:
            continue
        seen.add(p)
        todo.extend(children.get(p, []))
    return sum(size.get(p, 0) for p in seen) / 2**20, len(seen)


def measure_startup(appdata: str) -> tuple[list[float], list[float], int]:
    env = dict(os.environ, APPDATA=appdata)
    python = os.path.join(PROJECT, ".venv", "Scripts", "python.exe")
    starts, mems, count = [], [], 0
    for _ in range(RUNS):
        ready = os.path.join(tempfile.gettempdir(), f"lookahead-ready-{os.getpid()}-{time.time_ns()}")
        t0 = time.perf_counter()
        proc = subprocess.Popen([python, os.path.join(PROJECT, "main.py"), "--ready-file=" + ready],
                                env=env, cwd=PROJECT)
        try:
            while not os.path.exists(ready):
                if proc.poll() is not None or time.perf_counter() - t0 > 60:
                    raise RuntimeError("l'app non è arrivata al primo disegno")
                time.sleep(0.002)
            starts.append(time.perf_counter() - t0)
            time.sleep(5.0)                     # a riposo: scramble pronti, analisi finite
            mem, count = tree_memory_mb(proc.pid)
            mems.append(mem)
        finally:
            subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True)
            if os.path.exists(ready):
                os.remove(ready)
        time.sleep(1.0)
    return starts[1:], mems[1:], count


def measure_solve(appdata: str) -> tuple[list[float], int]:
    """Tempo da `add_solve` all'interfaccia aggiornata, nella sessione più grande."""
    os.environ["APPDATA"] = appdata
    os.environ["CSTIMERPRO_ANIMATIONS"] = "0"
    sys.path.insert(0, PROJECT)
    sys.path.insert(0, os.path.join(PROJECT, "tests"))
    from unittest.mock import patch
    from PyQt6.QtCore import Qt
    from PyQt6.QtWidgets import QApplication
    app = QApplication([])
    app.setStyle("Fusion")
    from cstimerpro.i18n import init_language
    from cstimerpro.paths import data_file, settings_file
    init_language(settings_file())
    from test_ui_speed import FakeScrambles, FakeStackmat
    patch("cstimerpro.ui.main_window.StackmatInput", FakeStackmat).start()
    patch("cstimerpro.ui.main_window.ScrambleManager", FakeScrambles).start()
    from cstimerpro.model import Store
    from cstimerpro.settings import Settings
    from cstimerpro.ui.main_window import MainWindow
    store = Store(data_file())
    biggest = max(store.sessions, key=lambda s: len(s.solves))
    store.current_id = biggest.id
    win = MainWindow(Settings(settings_file()), store)
    win.setAttribute(Qt.WidgetAttribute.WA_DontShowOnScreen)
    win.resize(1600, 900)
    win.show()
    end = time.monotonic() + 3.0
    while time.monotonic() < end:
        app.processEvents()
    times = []
    for i in range(25):
        t0 = time.perf_counter()
        win.add_solve(15000 + 37 * i, 0, "R U R' U'")
        app.processEvents()
        times.append((time.perf_counter() - t0) * 1000)
    return times[5:], len(biggest.solves)


def main():
    appdata = sys.argv[1]
    if os.path.normcase(os.path.abspath(appdata)) == os.path.normcase(os.environ.get("APPDATA", "")):
        raise SystemExit("Passa una copia dei dati, non la cartella APPDATA vera.")
    starts, mems, count = measure_startup(appdata)
    print(f"avvio fino al primo disegno: mediana {statistics.median(starts):.2f} s "
          f"(min {min(starts):.2f}, max {max(starts):.2f}, {len(starts)} avvii)")
    print(f"memoria a riposo: mediana {statistics.median(mems):.0f} MB in {count} processi")
    times, n = measure_solve(appdata)
    print(f"dopo una solve ({n} solve nella sessione): mediana {statistics.median(times):.1f} ms "
          f"(max {max(times):.1f})")
    sys.stdout.flush()                          # `os._exit` non svuota l'uscita
    os._exit(0)                                 # è una copia: niente salvataggi alla chiusura


if __name__ == "__main__":
    main()
