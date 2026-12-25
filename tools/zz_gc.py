import ast,gc,sys,time
s=open('tools/selftest.py',encoding='utf-8').read();print(sys.version.split()[0],sys.platform,len(s),'gc',gc.get_threshold())
def t(n,f):
    a=time.perf_counter();r=f();print(f'{n}: {time.perf_counter()-a:.2f}s',flush=True);return r
t('compile',lambda:compile(s,'x','exec'))
t('ast.parse gc on',lambda:ast.parse(s));gc.collect()
gc.disable();n=t('ast.parse gc off',lambda:ast.parse(s))
t('drop',lambda:n.body.clear());gc.enable();t('collect',gc.collect)
