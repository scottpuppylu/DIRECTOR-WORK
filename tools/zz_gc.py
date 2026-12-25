import ast,sys,time,re
s=open('tools/selftest.py',encoding='utf-8').read();print(sys.version.split()[0],sys.platform)
def t(n,f):
    a=time.perf_counter();r=f();print(f'{n}: {time.perf_counter()-a:.2f}s',flush=True);return r
t('whole',lambda:ast.parse(s))
L=s.splitlines(True)
for k in (8,32,128):
    out=[];size=len(s)//k;cur=[];n=0
    for line in L:
        if n>size and re.match(r'(def|class) ',line): out.append(''.join(cur));cur=[];n=0
        cur.append(line);n+=len(line)
    out.append(''.join(cur))
    def f():
        bad=0
        for x in out:
            try: ast.parse(x)
            except SyntaxError: bad+=1
        return bad
    print(len(out),'chunks, broken',t(f'{k} chunks',f))
b=s.encode();t('bytes',lambda:compile(b,'x','exec'));t('no f-strings',lambda:ast.parse(re.sub(r'\bf(["\'])',r'\1',s)))
