"""6.1.0 KI-517: the hooks of every action start sooner. Measured on 6.0.1 first: an ordinary Bash action waited about 350 ms, 40 to 60 of them for
patterns nobody used; an ordinary action does not ask git at all."""


def f610_tools(folder, *swaps):
    """A copy of the tools in FOLDER, with (file, old, new) changed."""
    folder.mkdir(parents=True)
    for item in TOOLS.iterdir():
        if item.is_file() and item.suffix in (".py", ".json") and item.name != "selftest.py":
            shutil.copy(item, folder / item.name)
    for file, old, new in swaps:
        f610_swap(folder / file, old, new)
    return folder


def f610_swap(path, old, new):
    text = path.read_text(encoding="utf-8")
    check(f"f610: {path.name} has the place to change once", text.count(old) == 1, f"{text.count(old)}x {old!r}")
    path.write_text(text.replace(old, new), encoding="utf-8")


def f610_guard(folder, repo, line, *mode):
    """(exit, all it said) of the guard as setup installs it."""
    done = subprocess.run([sys.executable, "-I", "-X", "utf8", str(folder / "safe_hook_guard.py"), "--rules", str(folder / "guard_rules.json"), *(mode or ("--mode", "block"))],
                          input=json.dumps({"hook_event_name": "PreToolUse", "session_id": "s", "cwd": str(repo), "tool_name": "Bash", "tool_input": {"command": line}}),
                          capture_output=True, encoding="utf-8", errors="replace", cwd=repo, timeout=180)
    return done.returncode, done.stdout + done.stderr


def f610_kept_back(folder):
    """How many patterns of hook_guard.py a start in FOLDER leaves for later."""
    fast = subprocess.run([sys.executable, "-I", "-X", "utf8", "-c", (
        "import importlib.util as u, sys\n"
        "def load(name):\n s = u.spec_from_file_location(name, sys.argv[1] + '/' + name + '.py'); m = u.module_from_spec(s); return s, m\n"
        "s, fast = load('fast_start'); s.loader.exec_module(fast)\n"
        "ready = fast.Ready(sys.argv[1]); s, guard = load('hook_guard')\n"
        "with ready.later(): s.loader.exec_module(guard)\n"
        "print(sum(type(v).__name__ == 'Later' for v in vars(guard).values()))"), str(folder)], capture_output=True, encoding="utf-8", timeout=120)
    return int(fast.stdout) if fast.returncode == 0 else fast.stderr[-300:]


F610_BAD = 'FD_DUP = re.compile(r"[\\d*]?>&(\\d+|-)")'  # every shell line goes through it


def test_f610_517_patterns_wait_until_used(tmp):
    """The second start leaves most patterns for later and answers the same. A pattern or a rule written wrong is reported at the start, before and
    after the tools were seen in order; what is remembered is worth nothing when it is damaged, old, of another Python or made up."""
    repo, good = tmp / "f610_repo", f610_tools(tmp / "f610_good" / "tools")
    f502_write(repo, {"src/app.py": "x=1\n"})
    lines = ["git status", "ls src", "git push origin main", "rm src/app.py", "cat .env", "git commit -m x 2>&1", "echo a > src/app.py"]
    first, second = ([f610_guard(good, repo, line) for line in lines] for _ in range(2))
    notes = list((good / "__pycache__").glob("dw_ready.*.json"))
    check("f610 later: the same answers from the first start on", first == second and [c for c, _ in first] == [0, 0, 2, 2, 2, 0, 0], [c for c, _ in first])
    kept = f610_kept_back(good)
    check("f610 later: most patterns wait", len(notes) == 1 and isinstance(kept, int) and kept > 50, (notes, kept))
    # taken as a pattern by re itself
    fast = load_tool_240("fast_start")
    later = fast.Later(re.compile, "a+", re.I)
    check("f610 later: re takes it as a pattern", re.sub(later, "-", "xAay") == "x-y" and isinstance(later, re.Pattern) and later.pattern == "a+" and later.flags & re.I
          and later.fullmatch("AA") and re.compile(later) is later)
    # what is remembered and worth nothing
    whole = json.loads(notes[0].read_text(encoding="utf-8")) if notes else {}
    for name, text in {"cut in half": notes[0].read_text(encoding="utf-8")[:40], "a list": "[]", "another Python": json.dumps(dict(whole, python="3.0")),
                       "other kinds": json.dumps(dict(whole, files=[1], rules={})), "no rules": json.dumps({k: v for k, v in whole.items() if k != "rules"})}.items() if notes else ():
        notes[0].write_text(text, encoding="utf-8")
        check(f"f610 later: {name}: all is prepared", f610_kept_back(good) == 0)
        check(f"f610 later: {name}: the same answer, and written anew", f610_guard(good, repo, lines[2]) == first[2] and (f610_kept_back(good) or 0) > 50)

    def reported(folder, *more):
        """[what is wrong] of a guard whose rules or patterns are broken: reading goes with a word, everything else stops, and it is said at the start."""
        out = []
        for line, want in (("git status", 0), ("git push origin main", 2), ("python make.py", 2)):
            code, text = f610_guard(folder, repo, line)
            out += [] if code == want and "HOOK_ERROR" in text and all(m in text for m in more) else [(line, code, text[:300])]
        return out
    for name, seen in (("never seen", False), ("seen in order before", True)):
        folder = f610_tools(tmp / f"f610_pattern{seen}" / "tools")
        if seen:
            f610_guard(folder, repo, "git status")
        f610_swap(folder / "hook_guard.py", F610_BAD, F610_BAD.replace('r"[', 'r"('))
        wrong = reported(folder, "missing )")
        check(f"f610 later: a pattern written wrong, {name}: reported at the start", not wrong and f610_kept_back(folder) not in range(1, 999), wrong)
        folder = f610_tools(tmp / f"f610_rule{seen}" / "tools")
        if seen:
            f610_guard(folder, repo, "git status")
        f610_rule(folder)
        wrong = reported(folder, "RulesError: bad rules file")
        check(f"f610 later: a rule written wrong, {name}: reported at the start", not wrong, wrong)
    # made up: the note says the broken file is in order
    folder = f610_tools(tmp / "f610_made_up" / "tools")
    f610_guard(folder, repo, "git status")
    f610_swap(folder / "hook_guard.py", F610_BAD, F610_BAD.replace('r"[', 'r"('))
    note, found = next((folder / "__pycache__").glob("dw_ready.*.json")), os.stat(folder / "hook_guard.py")
    said = json.loads(note.read_text(encoding="utf-8"))
    said["files"]["hook_guard.py"] = [found.st_mtime_ns, found.st_size]
    note.write_text(json.dumps(said), encoding="utf-8")
    check("f610 later: a note that is not true: still nothing goes unlooked", not reported(folder), reported(folder))
    # taken out
    for name, file, old, new, look in (
            ("a changed file", "fast_start.py", "self.files.get(os.path.basename(file)) == mark", "self.files.get(os.path.basename(file)) is not None",
             lambda f: (f610_swap(f / "hook_guard.py", "\nSIX = {", "\n# x\nSIX = {"), f610_kept_back(f))[1]),
            ("a changed rules file", "hook_guard.py", "if key is None or key not in READY.rules:", "if key is None or not READY.rules:",
             lambda f: (f610_rule(f), reported(f, "RulesError: bad rules file"))[1]),
            ("another Python", "fast_start.py", 'data["python"] == sys.version and ', "",
             lambda f: (f610_python(f), f610_kept_back(f))[1])):
        folder = f610_tools(tmp / f"f610_out_{name.split()[-2]}" / "tools", (file, old, new))
        f610_guard(folder, repo, "git status")
        killed(f"f610 later: {name}", look(folder))


def f610_rule(folder):
    """One rule of the copy gets a regex that is none."""
    path = folder / "guard_rules.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    next(m for r in data["rules"] if r["id"] == "G01" for m in ([r["match"]] if isinstance(r["match"], dict) else r["match"]))["cmd"] = ["git("]
    path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")


def f610_python(folder):
    path = next((folder / "__pycache__").glob("dw_ready.*.json"))
    path.write_text(json.dumps(dict(json.loads(path.read_text(encoding="utf-8")), python="3.0")), encoding="utf-8")
