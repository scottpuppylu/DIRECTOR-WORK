import cProfile,pstats,sys,runpy,io,re,time,subprocess
names=sys.argv[1].split(',');real=subprocess.Popen.__init__;runs=[]
for name in names:
    runs.clear()
    def init(self,args,*a,_r=real,**k):
        runs.append((time.perf_counter(),args if isinstance(args,str) else ' '.join(map(str,args))[:0]+' '.join(x.replace('\\','/').split('/')[-1] for x in map(str,args[:7])))); return _r(self,args,*a,**k)
    subprocess.Popen.__init__=init
    sys.argv=['tools/selftest.py','--jobs','1','--only',name]
    pr=cProfile.Profile();out,sys.stdout=sys.stdout,io.TextIOWrapper(io.BytesIO(),encoding="utf-8");t=time.time()
    try: pr.runcall(runpy.run_path,'tools/selftest.py',run_name='__main__')
    except SystemExit: pass
    finally: sys.stdout=out
    print('#####',name,round(time.time()-t),'s processes',len(runs))
    s=io.StringIO();pstats.Stats(pr,stream=s).sort_stats('cumulative').print_stats(45)
    print('\n'.join(re.sub(r'\S*[\\/]','',l)[:110] for l in s.getvalue().splitlines() if 'selftest' in l or 'test_' in l or 'parse' in l or 'compile' in l or 'wait' in l or 'scan' in l)[:2300])
    import collections
    c=collections.Counter(re.sub(r'\d+|[0-9a-f]{7,}','N',a.split(' -- ')[0])[:60] for _,a in runs);print(c.most_common(7))
