import re, json, sys
SRC=sys.argv[1] if len(sys.argv)>1 else 'FFXSaveEditor.java'
L=open(SRC,encoding='utf-8',errors='replace').read().split('\n')

BYTES=r'(?:new byte\[\]\{[^}]*\}|new byte\[\d+\]|[A-Za-z_]\w*(?:\[\d+\])?)'
ITEM=re.compile(r'new OptionItem\(this, "((?:[^"\\]|\\.)*)", ('+BYTES+r')\)')
def unq(s): return s.replace('\\"','"').replace("\\'","'").replace('\\\\','\\')

env={}          # byte-array variables (current values)
tables=[]       # extracted tables: dict(var,line,items)
cur={}          # open indexed arrays: var -> table dict

def parse_bytes(expr):
    expr=expr.strip()
    if expr=='null': return []
    m=re.fullmatch(r'new byte\[\]\{([^}]*)\}',expr)
    if m: return [int(x) & 0xFF for x in m.group(1).split(',') if x.strip()]
    m=re.fullmatch(r'new byte\[(\d+)\]',expr)
    if m: return [0]*int(m.group(1))
    m=re.fullmatch(r'([A-Za-z_]\w*)(?:\[(\d+)\])?',expr)
    if m:
        v=env[m.group(1)]
        return list(v[int(m.group(2))] if m.group(2) else v)
    raise ValueError(expr)

# the weapon-id helper: byArray[i] = [0x50, i]  for i<170, [0,0] for 170 (lines 1021-1033)
env['byArray']=[[0x50,i&0xFF] for i in range(170)]+[[0,0]]

ASSIGN_IDX=re.compile(r'^\s*(\w+)\[(\d+)\] = (-?\d+|\(byte\)-?\d+);$')
DECL_BYTES=re.compile(r'^\s*byte\[\] (\w+) = (new byte\[\d+\]|new byte\[\]\{[^}]*\});$')
ALLOC=re.compile(r'^\s*(?:OptionItem\[\] )?(\w+) = new OptionItem\[(\d+)\];$')
LIT=re.compile(r'^\s*(?:(?:final )?(?:OptionItem\[\]|Object\[\]|Object) )?([\w.\[\]]+) = new OptionItem\[\]\{(.*)\};$')
IDXITEM=re.compile(r'^\s*(\w+)\[(\d+)\] = (new OptionItem\(this, .*\));$')

for ln,l in enumerate(L,1):
    if ln<894: continue                      # data starts inside h()
    m=DECL_BYTES.match(l)
    if m:
        env[m.group(1)]=parse_bytes(m.group(2)); continue
    m=ASSIGN_IDX.match(l)
    if m and m.group(1) in env and isinstance(env[m.group(1)],list) and env[m.group(1)] and isinstance(env[m.group(1)][0],int):
        env[m.group(1)][int(m.group(2))]=int(re.sub(r'\(byte\)','',m.group(3)))&0xFF; continue
    m=ALLOC.match(l)
    if m:
        t={'var':m.group(1),'line':ln,'size':int(m.group(2)),'items':[None]*int(m.group(2))}
        cur[m.group(1)]=t; tables.append(t); continue
    m=IDXITEM.match(l)
    if m and m.group(1) in cur:
        im=ITEM.fullmatch(m.group(3))
        if im: cur[m.group(1)]['items'][int(m.group(2))]={'name':unq(im.group(1)),'bytes':parse_bytes(im.group(2))}
        continue
    m=LIT.match(l)
    if m and 'new OptionItem(' in m.group(2):
        items=[{'name':unq(a),'bytes':parse_bytes(b)} for a,b in ITEM.findall(m.group(2))]
        t={'var':m.group(1),'line':ln,'size':len(items),'items':items}
        tables.append(t)
json.dump(tables,open('tools/out/option_tables.json','w'),ensure_ascii=False)
print('tables:',len(tables))
for t in tables:
    miss=sum(1 for i in t['items'] if i is None)
    its=[i for i in t['items'] if i]
    if not its:
        print(f"{t['line']:5d} {t['var']:18s} n={t['size']:4d} (no literal items: filled by reference)"); continue
    print(f"{t['line']:5d} {t['var']:18s} n={t['size']:4d} missing={miss} first={its[0]['name'][:18]!r}:{its[0]['bytes']} last={its[-1]['name'][:18]!r}:{its[-1]['bytes']}")
