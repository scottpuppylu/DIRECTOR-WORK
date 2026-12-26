import collections, glob, json, os, pathlib, shutil, subprocess, sys, tempfile, time
if sys.argv[1] == "sum":
    rows = [json.loads(l) for f in glob.glob(r"D:\count\*") for l in open(f, encoding="utf-8")]
    n, s = collections.Counter(), collections.Counter()
    for what, t in rows:
        n[what] += 1; s[what] += t
    for what, t in s.most_common(60):
        print(f"COUNT {what:<40} n={n[what]} sum={t:.0f}s mean={t / n[what] * 1000:.0f}ms")
    print("COUNT all", len(rows), round(sum(s.values())))
    raise SystemExit
def took(name, *cmd, n=40, **k):
    t = time.time()
    for _ in range(n):
        subprocess.run(cmd, capture_output=True, **k)
    print(f"MICRO {name}: {(time.time() - t) / n * 1000:.0f} ms", flush=True)
print("MICRO git is", shutil.which("git"), "temp", tempfile.gettempdir(), shutil.disk_usage(tempfile.gettempdir()))
for g in (r"C:\Program Files\Git\bin\git.exe", r"C:\Program Files\Git\cmd\git.exe", r"C:\Program Files\Git\mingw64\bin\git.exe"):
    took(g + " rev-parse", g, "rev-parse", "HEAD")
took("python pass", sys.executable, "-I", "-c", "pass")
for place in [tempfile.gettempdir()]:
    for k in range(1):
        t = time.time()
        for i in range(20):
            d = tempfile.mkdtemp(dir=place); subprocess.run(["git", "init", "-q", d]); pathlib.Path(d, "a").write_text("x")
        print("MICRO init in", place, (time.time() - t) / 20 * 1000)
        t = time.time()
        for i in range(2000):
            pathlib.Path(place, f"f{i}").write_text("x")
        print("MICRO 2000 files in", place, round(time.time() - t, 2))
if sys.argv[1] == "count":
    pathlib.Path(r"D:\count").mkdir()
    p = pathlib.Path("tools/selftest.py"); s = p.read_bytes().decode("utf-8")
    a = "        return REAL_RUN(argv, *rest, **more)\n".replace("\n", "\r\n" if "\r\n" in s else "\n")
    assert s.count(a) == 1
    s = s.replace(a, '''        t_ = time.time()
        try:
            return REAL_RUN(argv, *rest, **more)
        finally:
            w_ = [str(x) for x in argv] if not isinstance(argv, str) else argv.split()
            while len(w_) > 2 and w_[1] in ("-C", "-c"):
                del w_[1:3]
            e_ = pathlib.PurePath(w_[0]).name.lower()
            n_ = e_ + " " + (w_[1] if "git" in e_ else next((pathlib.PurePath(x).name for x in w_[1:] if x.endswith(".py")), "-c") if "python" in e_ else "")
            with open("D:/count/%d" % os.getpid(), "a", encoding="utf-8") as f_:
                f_.write(json.dumps([n_, time.time() - t_]) + "\\n")
''')
    p.write_bytes(s.encode("utf-8"))
