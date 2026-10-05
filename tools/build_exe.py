r"""Crea l'installatore di Look Ahead: PyInstaller (vedi LookAhead.spec) e poi Inno Setup.

    .venv\Scripts\python.exe tools\build_exe.py            # dist\LookAhead-Setup.exe (installatore)
    .venv\Scripts\python.exe tools\build_exe.py --onedir   # solo la cartella dist\LookAhead\
    .venv\Scripts\python.exe tools\build_exe.py --onefile  # dist\LookAhead.exe (un file, avvio più lento)

L'installatore (installer/LookAhead.iss) copia la cartella in %LOCALAPPDATA%\Programs\Look Ahead e
crea i collegamenti: niente estrazione a ogni avvio, a differenza del file unico. Serve Inno Setup 6
(winget install JRSoftware.InnoSetup). Prima genera in build\ l'icona di Windows dal logo vettoriale
(cstimerpro/assets/logo.svg) e le informazioni di versione mostrate nelle proprietà del file.
"""

import os
import struct
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BUILD = os.path.join(ROOT, "build")
ICON_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
APP_VERSION = "1.0.0"

VERSION = """VSVersionInfo(
  ffi=FixedFileInfo(filevers={nums}, prodvers={nums}),
  kids=[
    StringFileInfo([StringTable('041004B0', [
      StringStruct('ProductName', 'Look Ahead'),
      StringStruct('FileDescription', 'Look Ahead'),
      StringStruct('FileVersion', '{ver}'),
      StringStruct('ProductVersion', '{ver}'),
      StringStruct('OriginalFilename', 'LookAhead.exe')])]),
    VarFileInfo([VarStruct('Translation', [1040, 1200])])
  ]
)
"""


def write_icon(path: str):
    """File .ico con un'immagine PNG per ogni dimensione (Windows Vista e successivi)."""
    from PyQt6.QtCore import QBuffer, QByteArray, QIODevice, QRectF, Qt
    from PyQt6.QtGui import QGuiApplication, QImage, QPainter
    from PyQt6.QtSvg import QSvgRenderer

    app = QGuiApplication.instance() or QGuiApplication(sys.argv[:1])
    renderer = QSvgRenderer(os.path.join(ROOT, "cstimerpro", "assets", "logo.svg"))
    images = []
    for size in ICON_SIZES:
        img = QImage(size, size, QImage.Format.Format_ARGB32)
        img.fill(Qt.GlobalColor.transparent)
        p = QPainter(img)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        renderer.render(p, QRectF(0, 0, size, size))
        p.end()
        data = QByteArray()
        buf = QBuffer(data)
        buf.open(QIODevice.OpenModeFlag.WriteOnly)
        img.save(buf, "PNG")
        images.append((size, bytes(data)))
    del app
    offset = 6 + 16 * len(images)
    head = struct.pack("<HHH", 0, 1, len(images))
    entries, blobs = b"", b""
    for size, png in images:
        side = 0 if size >= 256 else size           # 0 = 256 nel formato ICO
        entries += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(png), offset)
        offset += len(png)
        blobs += png
    with open(path, "wb") as f:
        f.write(head + entries + blobs)


def find_iscc() -> str:
    for base in (os.path.join(os.environ.get("LOCALAPPDATA", ""), "Programs"),
                 os.environ.get("ProgramFiles(x86)", ""), os.environ.get("ProgramFiles", "")):
        path = os.path.join(base, "Inno Setup 6", "ISCC.exe")
        if os.path.isfile(path):
            return path
    raise SystemExit("Inno Setup 6 non trovato: winget install JRSoftware.InnoSetup")


def main():
    onefile = "--onefile" in sys.argv
    installer = not onefile and "--onedir" not in sys.argv
    iscc = find_iscc() if installer else None          # se manca, meglio saperlo subito
    os.makedirs(BUILD, exist_ok=True)
    write_icon(os.path.join(BUILD, "logo.ico"))
    nums = tuple(int(n) for n in APP_VERSION.split(".")) + (0,)
    with open(os.path.join(BUILD, "version.txt"), "w", encoding="utf-8") as f:
        f.write(VERSION.format(nums=nums, ver=APP_VERSION))
    env = dict(os.environ)
    env["LOOKAHEAD_ONEDIR"] = "0" if onefile else "1"
    cmd = [sys.executable, "-m", "PyInstaller", "--noconfirm", "--clean", "LookAhead.spec"]
    code = subprocess.call(cmd, cwd=ROOT, env=env)
    if code or not installer:
        raise SystemExit(code)
    raise SystemExit(subprocess.call([iscc, "/Q", f"/DAppVersion={APP_VERSION}",
                                      os.path.join(ROOT, "installer", "LookAhead.iss")], cwd=ROOT))


if __name__ == "__main__":
    main()
