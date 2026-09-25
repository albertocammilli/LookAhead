import ast,json,re,copy
from pathlib import Path
from _extract_messages import message
items=json.loads(Path('tools/_messages.json').read_text(encoding='utf-8'))
translations={}
for line in Path('tools/_translations.tsv').read_text(encoding='utf-8-sig').splitlines():
    if not line:continue
    n,text=line.split('|',1)
    translations[items[int(n)]['text']]=text.replace('\\n','\n').replace('\\t','\t')
# Short labels omitted by the initial extraction heuristic.
translations.update(dict(zip(['gennaio','febbraio','marzo','aprile','maggio','giugno','luglio','agosto','settembre','ottobre','novembre','dicembre'], ['January','February','March','April','May','June','July','August','September','October','November','December'])))
translations.update(dict(zip(['gen','feb','mar','apr','mag','giu','lug','ago','set','ott','nov','dic'], ['Jan','Feb','Mar','Apr','May','Jun','Jul','Aug','Sep','Oct','Nov','Dec'])))
translations.update(dict(zip(['lun','mer','gio','ven','sab','dom'], ['Mon','Wed','Thu','Fri','Sat','Sun'])))
translations.update({'sabato':'Saturday','domenica':'Sunday','facoltativo':'optional','tentativo':'attempt','tentativi':'attempts','riuscite':'successful','sotto':'under','scesi':'fallen','saliti':'risen','prossimo':'next','pronto':'ready','spento':'off','fermo':'stopped','nessun segnale':'no signal','più veloce':'faster','più lento':'slower','giorni di fila':'consecutive days','secondi':'seconds','Su':'Up',' e ':' and ',' giorni':' days',' in ':' in '})
# The weekday abbreviation shares 'mar' with March; use an explicit date formatter later.
Path('cstimerpro/locales').mkdir(exist_ok=True)
Path('cstimerpro/locales/en.json').write_text(json.dumps(translations,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')

class Localize(ast.NodeTransformer):
    def visit_Constant(self,n):
        if isinstance(n.value,str) and n.value in translations:
            return ast.copy_location(ast.Call(ast.Name('tr',ast.Load()),[ast.Constant(n.value)],[]),n)
        return n
    def visit_JoinedStr(self,n):
        key=message(n)
        fields=[]
        for val in n.values:
            if isinstance(val,ast.FormattedValue):
                val.value=self.visit(val.value)
                if val.format_spec:val.format_spec=self.visit(val.format_spec)
                fields.append(ast.JoinedStr([val]))
        if key in translations:
            return ast.copy_location(ast.Call(ast.Name('tr',ast.Load()),[ast.Constant(key),*fields],[]),n)
        return n

skip={'i18n.py','search.py'}
for p in Path('cstimerpro').rglob('*.py'):
    if p.name in skip:continue
    source=p.read_text(encoding='utf-8-sig'); tree=ast.parse(source)
    docs={id(n.body[0].value) for n in ast.walk(tree) if isinstance(n,(ast.Module,ast.ClassDef,ast.FunctionDef,ast.AsyncFunctionDef)) and n.body and isinstance(n.body[0],ast.Expr) and isinstance(n.body[0].value,ast.Constant)}
    parents={id(c):n for n in ast.walk(tree) for c in ast.iter_child_nodes(n)}
    lines=source.encode('utf-8').splitlines(keepends=True); offsets=[0]
    for line in lines:offsets.append(offsets[-1]+len(line))
    edits=[]
    for n in ast.walk(tree):
        if not isinstance(n,(ast.Constant,ast.JoinedStr)) or id(n) in docs:continue
        ancestor=parents.get(id(n)); nested=False
        while ancestor:
            if isinstance(ancestor,ast.JoinedStr):nested=True;break
            ancestor=parents.get(id(ancestor))
        if nested:continue
        before=ast.dump(n)
        changed=Localize().visit(copy.deepcopy(n))
        if ast.dump(changed)==before:continue
        # Date abbreviations and set() keys need contextual protection.
        if isinstance(n,ast.Constant) and n.value in {'set','mar','apr','nov','feb','gen','mag','giu','lug','ago','ott','dic','lun','mer','gio','ven','sab','dom'}:
            ancestor=parents.get(id(n)); allow=False
            while ancestor:
                if isinstance(ancestor,ast.Assign) and any(isinstance(t,ast.Name) and t.id in {'MONTHS','MONTHS_SHORT','WEEKDAYS','WEEKDAYS_SHORT'} for t in ancestor.targets):allow=True
                ancestor=parents.get(id(ancestor))
            if not allow:continue
        edits.append((offsets[n.lineno-1]+n.col_offset,offsets[n.end_lineno-1]+n.end_col_offset,ast.unparse(changed).encode('utf-8')))
    if not edits:continue
    data=source.encode('utf-8')
    for a,b,replacement in sorted(edits,reverse=True):data=data[:a]+replacement+data[b:]
    source=data.decode('utf-8')
    imp='from cstimerpro.i18n import tr\n'
    # All modules use the absolute package import, including worker processes.
    tree=ast.parse(source)
    after=0
    if tree.body and isinstance(tree.body[0],ast.Expr) and isinstance(tree.body[0].value,ast.Constant):after=tree.body[0].end_lineno
    for node in tree.body:
        if isinstance(node,ast.ImportFrom) and node.module=='__future__':after=node.end_lineno
    lines=source.splitlines(keepends=True);lines.insert(after,'\n'+imp)
    p.write_text(''.join(lines),encoding='utf-8')
print(f'{len(translations)} messages translated')

