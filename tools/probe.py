import collections, json, os, pathlib, subprocess, sys
place = pathlib.Path(os.environ["RUNNER_TEMP"], "count")
place.mkdir(exist_ok=True)
p = pathlib.Path("tools/selftest.py")
s = p.read_text(encoding="utf-8")
a = "        return REAL_RUN(argv, *rest, **more)\n"
assert s.count(a) == 1
s = s.replace(a, '''        w_ = [str(x) for x in argv] if not isinstance(argv, str) else argv.split()
        f_, at_ = sys._getframe(1), []
        while f_ and len(at_) < 4:
            at_.append(pathlib.PurePath(f_.f_code.co_filename).name + ":" + f_.f_code.co_name)
            f_ = f_.f_back
        with open(PLACE + "/%d" % os.getpid(), "a", encoding="utf-8") as o_:
            o_.write(json.dumps([pathlib.PurePath(w_[0]).name, next((x for x in w_[1:] if x in ("rev-parse", "log", "diff", "commit", "add", "init", "cat-file", "ls-tree", "check-ignore")), "-"), at_, str(more.get("cwd")), w_[1:]]) + "\\n")
        return REAL_RUN(argv, *rest, **more)
'''.replace("PLACE", repr(place.as_posix())))
p.write_text(s, encoding="utf-8")
subprocess.run([sys.executable, "-I", "-X", "utf8", "tools/selftest.py", "--jobs", "4"])
c1, c2, c3 = collections.Counter(), collections.Counter(), collections.Counter()
last, twice = None, collections.Counter()
for f in place.iterdir():
    for line in f.read_text(encoding="utf-8").splitlines():
        exe, what, at, cwd, args = json.loads(line)
        c1[at[0] + " < " + at[1]] += 1
        c2[at[0].split(":")[0] + " " + what] += 1
        if [exe, args, cwd] == last:
            twice[at[0] + " " + what] += 1
        last = [exe, args, cwd]
for name, c in (("CALLER", c1), ("FILE", c2), ("SAME_AS_THE_ONE_BEFORE", twice)):
    print(name, sum(c.values()))
    for what, n in c.most_common(45):
        print("  ", name, n, what)
