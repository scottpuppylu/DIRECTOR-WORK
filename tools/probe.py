import collections, json, os, pathlib, shutil, subprocess, sys, tempfile, time
place = pathlib.Path(os.environ["RUNNER_TEMP"], "count")
place.mkdir(exist_ok=True)
SUITE = [sys.executable, "-I", "-X", "utf8", "tools/selftest.py", "--jobs", "4"]
outer = shutil.which("git")
core = pathlib.Path(subprocess.run([outer, "--exec-path"], capture_output=True, text=True).stdout.strip())
inner = [p for p in (core / "git.exe", core.parent.parent / "bin" / "git.exe") if p.is_file()]
print("MICRO outer", outer, "inner", inner, os.environ.get("PROCESSOR_IDENTIFIER"), flush=True)


def took(name, *cmd, n=40):
    t = time.time()
    for _ in range(n):
        subprocess.run(cmd, capture_output=True)
    print(f"MICRO {name}: {(time.time() - t) / n * 1000:.0f} ms", flush=True)


for g in (outer, *inner):
    took(f"{g} rev-parse", str(g), "rev-parse", "HEAD")
    d = tempfile.mkdtemp()
    took(f"{g} init", str(g), "init", "-q", d)
took("python pass", sys.executable, "-I", "-c", "pass")
if sys.argv[1] == "compare":
    for k in range(2):
        for what, path in (("outer", None), ("inner", str(inner[-1].parent))):
            env = dict(os.environ, **({"PATH": path + os.pathsep + os.environ["PATH"]} if path else {}))
            t = time.time()
            out = subprocess.run([*SUITE, "--part", "3/10"], env=env, capture_output=True, encoding="utf-8", errors="replace").stdout
            print("COMPARE", what, k, round(time.time() - t), [x for x in out.splitlines() if x.startswith(("selftest:", "FAIL"))][-6:], flush=True)
else:
    p = pathlib.Path("tools/selftest.py")
    s = p.read_bytes().decode("utf-8")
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
            with open(PLACE + "/%d" % os.getpid(), "a", encoding="utf-8") as f_:
                f_.write(json.dumps([n_, time.time() - t_]) + "\\n")
'''.replace("PLACE", repr(place.as_posix())))
    p.write_bytes(s.encode("utf-8"))
    for part in ("1/5", "3/5"):
        subprocess.run([*SUITE, "--part", part])
    n, s = collections.Counter(), collections.Counter()
    for f in place.iterdir():
        for line in f.read_text(encoding="utf-8").splitlines():
            what, t = json.loads(line)
            n[what] += 1
            s[what] += t
    for what, t in s.most_common(45):
        print(f"COUNT {what:<40} n={n[what]} sum={t:.0f}s mean={t / n[what] * 1000:.0f}ms")
    print("COUNT all", sum(n.values()), round(sum(s.values())))
