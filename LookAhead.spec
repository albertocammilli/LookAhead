# -*- mode: python ; coding: utf-8 -*-
"""Eseguibile di Look Ahead (PyInstaller), alleggerito: solo i pezzi di Qt e numpy che l'app usa.

    .venv\\Scripts\\python.exe tools\\build_exe.py           # un solo file: dist\\LookAhead.exe
    .venv\\Scripts\\python.exe tools\\build_exe.py --onedir  # cartella (avvio più rapido, per le prove)

L'icona (build\\logo.ico) la genera tools/build_exe.py da cstimerpro/assets/logo.svg.
"""

import os
import re

ONEDIR = os.environ.get("LOOKAHEAD_ONEDIR") == "1"

# moduli che l'app non importa mai: fuori anche se qualche hook li tirasse dentro
EXCLUDES = [
    "tkinter", "unittest", "pydoc", "doctest", "test", "lib2to3", "sqlite3", "xmlrpc", "pdb",
    "setuptools", "pkg_resources", "pip", "distutils",
    "asyncio", "curses", "lzma", "bz2", "compression.zstd", "_zstd",
    "ssl", "_ssl", "_hashlib",          # hashlib usa le sue versioni interne (sha1): niente OpenSSL
    "numpy.f2py", "numpy.testing", "numpy.distutils", "numpy.random", "numpy.fft",
    "numpy.polynomial", "numpy.matlib", "numpy.typing",      # numpy.ma serve (np.unique)
    "PyQt6.QtOpenGL", "PyQt6.QtOpenGLWidgets", "PyQt6.QtQml", "PyQt6.QtQuick",
    "PyQt6.QtQuickWidgets", "PyQt6.QtPdf", "PyQt6.QtPrintSupport", "PyQt6.QtSql", "PyQt6.QtTest",
    "PyQt6.QtWebEngineCore", "PyQt6.QtWebEngineWidgets", "PyQt6.QtDBus", "PyQt6.QtBluetooth",
    "PyQt6.QtNfc", "PyQt6.QtPositioning", "PyQt6.QtSensors", "PyQt6.QtSerialPort", "PyQt6.QtXml",
    "PyQt6.QtSvgWidgets", "PyQt6.QtHelp", "PyQt6.QtDesigner", "PyQt6.Qt3DCore", "PyQt6.QtCharts",
    "PyQt6.QtSpatialAudio", "PyQt6.QtRemoteObjects", "PyQt6.QtStateMachine",
]

# file di Qt da non distribuire (percorso di destinazione, con "/")
DROP = [
    r"opengl32sw\.dll$", r"d3dcompiler_\d+\.dll$",
    r"/plugins/(?!platforms/qwindows|imageformats/q(jpeg|gif|webp|ico)|multimedia/windowsmedia"
    r"|texttospeech/qtexttospeech_(sapi|winrt)).*",
    r"(^|/)(av(codec|format|util|filter|device)|swscale|swresample)-\d+\.dll$",   # FFmpeg
    r"/translations/(?!qtbase_it\.qm$).*",
    r"Qt6(Quick|Qml|QmlModels|QmlMeta|QmlWorkerScript|Pdf|OpenGL|OpenGLWidgets|VirtualKeyboard"
    r"|Sql|Test|Xml|DBus|Designer|Help|Charts|Positioning|Sensors|WebSockets"
    r"|SvgWidgets|PrintSupport|ShaderTools|Concurrent|SpatialAudio|LabsAnimation)\w*\.dll$",
    r"cstimerpro/assets/flame\.json$",     # non usato dall'app
]
_drop = re.compile("|".join(f"(?:{d})" for d in DROP), re.IGNORECASE)


def keep(toc):
    return [t for t in toc if not _drop.search(t[0].replace("\\", "/"))]


a = Analysis(
    ["main.py"],
    pathex=["."],
    binaries=[],
    datas=[
        ("cstimerpro/assets", "cstimerpro/assets"),
        ("cstimerpro/locales", "cstimerpro/locales"),
    ],
    hiddenimports=["PyQt6.QtSvg"],
    excludes=EXCLUDES,
    noarchive=False,
    optimize=2,
)
a.binaries = keep(a.binaries)
a.datas = keep(a.datas)

pyz = PYZ(a.pure)

common = dict(
    name="LookAhead",
    debug=False,
    strip=False,
    upx=False,          # UPX su Qt rallenta l'avvio e fa scattare gli antivirus
    console=False,
    icon="build/logo.ico",
    version="build/version.txt",
)

if ONEDIR:
    exe = EXE(pyz, a.scripts, [], exclude_binaries=True, **common)
    coll = COLLECT(exe, a.binaries, a.datas, strip=False, upx=False, name="LookAhead")
else:
    exe = EXE(pyz, a.scripts, a.binaries, a.datas, [], runtime_tmpdir=None, **common)
