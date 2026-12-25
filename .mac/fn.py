import re,sys,hashlib,subprocess
d={};n=None;c=0
for l in open(sys.argv[1],errors='replace'):
    m=re.match(r'^(?:[0-9a-f]+ )?<(.*)>:',l)
    if m: n=m.group(1); d.setdefault(n,[]); continue
    if n is None or 'nop' in l: continue
    t=re.sub(r'\s+',' ',re.sub(r'(;|//).*','',l)).strip()
    t=re.sub(r'0x[0-9a-f]+ <([^>+]*)[^>]*>',r'\1',t)
    if t.startswith('adrp') : t='adrp'
    t=re.sub(r'(add x\d+, x\d+, )#0x.*',r'\1',t)
    t=re.sub(r'silkc_[0-9a-f]*','H',t)
    d[n].append(t)
for k in d: print(hashlib.sha1('\n'.join(d[k]).encode()).hexdigest()[:10],len(d[k]),re.sub(r'silkc_[0-9a-f]*','H',k))
