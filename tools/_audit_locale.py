import ast,json,re
from pathlib import Path
cat=json.loads(Path('cstimerpro/locales/en.json').read_text(encoding='utf-8'))
rows=[]
for p in Path('cstimerpro').rglob('*.py'):
    if p.name in {'i18n.py','search.py'}:continue
    tree=ast.parse(p.read_text(encoding='utf-8-sig'))
    parents={id(c):n for n in ast.walk(tree) for c in ast.iter_child_nodes(n)}
    docs={id(n.body[0].value) for n in ast.walk(tree) if isinstance(n,(ast.Module,ast.ClassDef,ast.FunctionDef,ast.AsyncFunctionDef)) and n.body and isinstance(n.body[0],ast.Expr) and isinstance(n.body[0].value,ast.Constant)}
    for n in ast.walk(tree):
        if not isinstance(n,ast.Constant) or not isinstance(n.value,str) or id(n) in docs:continue
        parent=parents.get(id(n))
        if isinstance(parent,ast.Call) and isinstance(parent.func,ast.Name) and parent.func.id=='tr' and parent.args[0] is n:continue
        t=n.value
        if re.search('[àèéìòù]|\\b(solve|tempo|giorn|ore|settim|mese|anno|più|meno|nessun|ultima|primo|solit|senza|con |per |del |della|tutti|il |la |un |non |sono|ogni|dopo|sotto|sopra|fatto|battut|stato|faccia|prima|alcun|sces|salit)',t,re.I):
            if not ('font-size' in t and len(t)>1000):rows.append(f'{p}:{n.lineno} {t!r}')
Path('tools/_untranslated.txt').write_text('\n'.join(rows),encoding='utf-8')
