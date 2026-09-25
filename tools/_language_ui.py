from pathlib import Path
import json
p=Path('main.py');s=p.read_text(encoding='utf-8');s=s.replace('    from PyQt6.QtCore import Qt','    from PyQt6.QtCore import Qt, QLocale, QTranslator, QLibraryInfo');s=s.replace('    from cstimerpro.model import Store','    from cstimerpro.i18n import init_language, language, qt_locale_name\n    from cstimerpro.paths import settings_file\n    init_language(settings_file())\n    QLocale.setDefault(QLocale(qt_locale_name()))\n    from cstimerpro.model import Store');s=s.replace('    app.setStyle("Fusion")','    app.setStyle("Fusion")\n    qt_translator = QTranslator(app)\n    qt_translator.load("qtbase_" + language(), QLibraryInfo.path(QLibraryInfo.LibraryPath.TranslationsPath))\n    app.installTranslator(qt_translator)');p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/ui/settings_dialog.py');s=p.read_text(encoding='utf-8');s=s.replace('    (tr(\'ALTRO\'), [','    (tr(\'ALTRO\'), [\n        ("language", tr("Lingua"), "info"),');pos=s.index('    def _page_data(self):');s=s[:pos]+'''    def _page_language(self):
        from ..i18n import LANGUAGES, language
        from .icons import flag_icon
        w, v = self._page(tr("Lingua"), tr("Lingua dell'interfaccia, dei messaggi e dei documenti esportati."))
        f = self._section(v, tr("LINGUA"))
        combo = QComboBox()
        combo.setIconSize(QSize(24, 16))
        for code, label in LANGUAGES.items():
            combo.addItem(flag_icon(code), label, code)
        combo.setCurrentIndex(combo.findData(self.s["language"]))
        f.addRow(tr("Lingua"), combo)
        f.addRow("", self._hint(tr("La lingua si applica al riavvio. I tuoi nomi, commenti e ricostruzioni restano come li hai scritti.")))
        restart = QPushButton(tr("Riavvia ora per applicare"))
        restart.setProperty("primary", True)
        restart.setVisible(self.s["language"] != language())
        restart.clicked.connect(self._restart)
        combo.currentIndexChanged.connect(lambda: (self.s.set("language", combo.currentData()),
                                                   restart.setVisible(combo.currentData() != language())))
        f.addRow("", restart)
        v.addStretch(1)
        return w

''' + s[pos:];p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/ui/icons.py');s=p.read_text(encoding='utf-8');s+='''

def flag_icon(code: str) -> QIcon:
    """Small vector flags, independent of platform emoji support."""
    pm = QPixmap(72, 48)
    pm.fill(QColor("white"))
    p = QPainter(pm)
    if code == "it":
        p.fillRect(0, 0, 24, 48, QColor("#009246"))
        p.fillRect(48, 0, 24, 48, QColor("#ce2b37"))
    else:
        p.fillRect(0, 0, 72, 48, QColor("#012169"))
        p.setPen(QPen(QColor("white"), 12))
        p.drawLine(0, 0, 72, 48)
        p.drawLine(0, 48, 72, 0)
        p.setPen(QPen(QColor("#c8102e"), 5))
        p.drawLine(0, 0, 72, 48)
        p.drawLine(0, 48, 72, 0)
        p.fillRect(27, 0, 18, 48, QColor("white"))
        p.fillRect(0, 15, 72, 18, QColor("white"))
        p.fillRect(31, 0, 10, 48, QColor("#c8102e"))
        p.fillRect(0, 19, 72, 10, QColor("#c8102e"))
    p.end()
    return QIcon(pm)
''';p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/settings.py');s=p.read_text(encoding='utf-8').replace('SECTIONS = {','SECTIONS = {\n    "language": ["language"],');p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/model.py');s=p.read_text(encoding='utf-8').replace('^Sessione (', '^(?:Sessione|Session) (');p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/analysis.py');s=p.read_text(encoding='utf-8');a=s.index('WEEKDAYS_SHORT = ');b=s.index('\n',a);s=s[:a]+'WEEKDAYS_SHORT = [day[:3] for day in WEEKDAYS]'+s[b:];p.write_text(s,encoding='utf-8')
for name in ('sounds.py','solve_detail.py','profile_pages.py'):
    p=Path('cstimerpro/ui')/name;s=p.read_text(encoding='utf-8');s=s.replace('QLocale(QLocale.Language.Italian, QLocale.Country.Italy)', 'QLocale(qt_locale_name())').replace('QLocale("it_IT")','QLocale(qt_locale_name())')
    s=s.replace('from __future__ import annotations','from __future__ import annotations\n\nfrom cstimerpro.i18n import qt_locale_name')
    p.write_text(s,encoding='utf-8')
p=Path('cstimerpro/locales/en.json');d=json.loads(p.read_text(encoding='utf-8'));d.update({"Lingua":"Language","LINGUA":"LANGUAGE","Lingua dell'interfaccia, dei messaggi e dei documenti esportati.":"Language for the interface, messages and exported documents.","La lingua si applica al riavvio. I tuoi nomi, commenti e ricostruzioni restano come li hai scritti.":"Language changes apply after restarting. Your names, comments and reconstructions stay as you wrote them."});p.write_text(json.dumps(d,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
