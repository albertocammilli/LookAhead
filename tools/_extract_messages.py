import ast,json,re
from pathlib import Path

def message(n):
    if isinstance(n,ast.Constant) and isinstance(n.value,str):return n.value
    if isinstance(n,ast.JoinedStr):
        out='';i=0
        for v in n.values:
            if isinstance(v,ast.Constant):out+=v.value.replace('{','{{').replace('}','}}')
            else:out+='{'+str(i)+'}';i+=1
        return out
    return None

rows={}
for p in Path('cstimerpro').rglob('*.py'):
    if p.name=='i18n.py':continue
    s=p.read_text(encoding='utf-8');tree=ast.parse(s)
    parents={c:n for n in ast.walk(tree) for c in ast.iter_child_nodes(n)}
    docs={n.body[0].value for n in ast.walk(tree) if isinstance(n,(ast.Module,ast.ClassDef,ast.FunctionDef,ast.AsyncFunctionDef)) and n.body and isinstance(n.body[0],ast.Expr) and isinstance(n.body[0].value,ast.Constant)}
    for n in ast.walk(tree):
        text=message(n)
        if not text or n in docs:continue
        parent=parents.get(n)
        if isinstance(parent,ast.JoinedStr):continue
        if not re.search('[A-Za-zÀ-ÿ]',text):continue
        if '\n' in text and ('QWidget' in text or 'font-size:' in text):continue
        if re.match(r'^(https?://|[A-Za-z]:\\|[rRfF]?\\|#)',text):continue
        if re.fullmatch(r'[a-z0-9_.:/@-]+',text) and text not in {'oggi','ieri','giorno','giorni','mese','mesi','settimana','settimane','anno','anni','singolo','media','mediana','migliore','peggiore','nessuno','nessuna','tutti','tutte','caso','casi','primo','prima','volta','volte','meglio','peggio','attivo','scaduto','completato','bianco','giallo','rosso','verde','arancione','blu','sessione','sessioni','ora','ore','minuti','secondi','sempre','personalizzato','quando','record','solito','risolto','sconosciuto','conteggio','freddo','caldo','normale','totale','ultimo'}:continue
        if not re.search(r'[A-Za-zÀ-ÿ]{3}',text):continue
        if text.startswith(('background:','color:','Q','border:','font-','padding:','combobox')) and (':' in text or '{' in text) and not re.search(r'[àèéìòù]|[Ss]olve|[Tt]empo',text):continue
        # Regular expression and internal format tokens are never translation messages.
        if '\\' in text and ('(?P<' in text or '\\d' in text or '\\s' in text or '^' in text):continue
        if text not in rows:rows[text]={'text':text,'locations':[]}
        rows[text]['locations'].append(f'{p.as_posix()}:{n.lineno}')
items=list(rows.values())
Path('tools/_messages.json').write_text(json.dumps(items,ensure_ascii=False,indent=2),encoding='utf-8')
Path('tools/_messages.txt').write_text('\n'.join(f'{i}\t{x["text"]!r}\t{x["locations"][0]}' for i,x in enumerate(items)),encoding='utf-8')
print(len(items))
