"""6.0.0 乙3b: an upgrade that is cut off, the way back to the version before, what an upgrade makes and asks (KI-360, KI-422, KI-426)."""

import io
import zipfile

B3B_TOOLS = ("hook_guard.py", "setup_check.py", "a.py")


def b3b_run(swaps, *args, cwd=None):
    """install.py as its own process, with some text of it replaced: {old: new} (a program that ends in the middle)."""
    source = (TOOLS / "install.py").read_text(encoding="utf-8")
    for old, new in swaps.items():
        if source.count(old) != 1:
            failures.append(f"b3b anchor found {source.count(old)} times, not once: {old!r}")
        source = source.replace(old, new)
    code = "import sys\n__file__ = sys.argv[1]\nsys.argv = sys.argv[1:]\nexec(compile(sys.stdin.buffer.read().decode('utf-8'), __file__, 'exec'))"
    env = {k: v for k, v in os.environ.items() if k != "CLAUDE_CODE_SESSION_ID"}
    done = subprocess.run([sys.executable, "-I", "-X", "utf8", "-c", code, str(TOOLS / "install.py"), *map(str, args)], input=source.encode("utf-8"),
                          capture_output=True, cwd=cwd, env=env)
    return done.returncode, (done.stdout + done.stderr).decode("utf-8", "replace")


def b3b_rules(folder, version):
    """A small rules checkout; 6.0.0 has the tools 5.1.0 has not."""
    names = B3B_TOOLS + (("safe_hook_guard.py", "consent.py", "request_ledger.py", "poll_hint.py") if version == "6.0.0" else ())
    f502_write(folder, {"VERSION": version + "\n", **{f"tools/{n}": f"# {version}\n" for n in names}})
    return folder


def b3b_project(root):
    """A repository with 5.1.0, a hook of its own and a check of its own; -> (repository, tools folder, old rules, new rules)."""
    old, new, repo = b3b_rules(root / "old", "5.1.0"), b3b_rules(root / "new", "6.0.0"), root / "proj"
    tools = repo / "DIRECTOR" / "tools"
    f502_write(repo, {"DIRECTOR/DIRECTOR_LOG.md": "# log\n", "DIRECTOR/director_work.json": '{\n  "window": 250000,\n  "mine": [1, 2]\n}\n',
                      "DIRECTOR/tools/local_checks/mine.py": "# mine\n"})
    subprocess.run(["git", "init", "-q", str(repo)], check=True, capture_output=True)
    code, out = b3b_run({}, "install", "--rules", old, "--to", tools, "--execute")
    check("b3b fixture: 5.1.0 is in", code == 0 and "INSTALL: DONE version=5.1.0" in out, out[-600:])
    return repo, tools, old, new


def b3b_settings(repo, tools, guard="safe_hook_guard.py", data=None):
    path = repo / ".claude" / "settings.local.json"
    line = f'"{pathlib.Path(sys.executable).as_posix()}" -I -X utf8 "{tools.as_posix()}/%s"'
    path.parent.mkdir(exist_ok=True)
    path.write_text(json.dumps(data or {"hooks": {
        "PreToolUse": [{"matcher": "*", "hooks": [{"type": "command", "command": line % guard + " --profile director"}]},
                       {"matcher": "Bash", "hooks": [{"type": "command", "command": "python mine.py"}]}],
        "PostToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": line % "poll_hint.py"}, {"type": "command", "command": "python mine.py"}]}]},
        "permissions": {"allow": ["Bash(ls:*)"]}}, indent=2), encoding="utf-8")
    return path


def b3b_version(tools):
    try:
        return json.loads((tools / "INSTALL_MANIFEST.json").read_text(encoding="utf-8"))["version"]
    except OSError:
        return None


B3B_END = "import os as _o; _o._exit(9)"
B3B_CUTS = {
    "while it copies": ({"            if digest(dest) != item[\"sha256\"] or": f"            {B3B_END}\n            if digest(dest) != item[\"sha256\"] or"}, "5.1.0"),
    "between the two renames": ({"    try:\n        os.replace(staging, to)\n": f"    {B3B_END}\n    try:\n        os.replace(staging, to)\n"}, None),
    "after the swap": ({"        if code == 0:  # 6.0.0 (KI-422)\n": f"        {B3B_END}\n        if code == 0:\n"}, "6.0.0"),
}


def test_b3b_cut_off_upgrade(tmp):
    """KI-422: a program that ends in the middle of an upgrade, at three places: the same command goes on, and `rollback` goes back."""
    for number, (where, (swaps, there)) in enumerate(B3B_CUTS.items()):
        for way in ("again", "back"):
            repo, tools, old, new = b3b_project(tmp / f"cut{number}{way}")
            before = {p.name: p.read_bytes() for p in tools.glob("*.py")}
            up = ("install", "--rules", new, "--to", tools, "--execute")
            code, out = b3b_run(swaps, *up)
            check(f"b3b {where}: the program is gone and its lock is there", code == 9 and (tools.parent / "tools.install.lock").is_dir(), out[-300:])
            check(f"b3b {where}: what is in place", b3b_version(tools) == there, str(b3b_version(tools)))
            if way == "again":
                code, out = b3b_run({}, *up[:-1])
                check(f"b3b {where}: a dry run says so and changes nothing", code == 0 and ("~ INTERRUPTED" in out or there == "6.0.0")
                      and b3b_version(tools) == there, out[-500:]) if there else None
                code, out = b3b_run({}, *up)
                check(f"b3b {where}: the same command finishes it", code == 0 and "~ RECOVERED" in out and b3b_version(tools) == "6.0.0", out[-700:])
                check(f"b3b {where}: also what comes after the swap", "升到 6.0.0" in (tools.parent / "UPGRADES.md").read_text(encoding="utf-8")
                      and (tools.parent / "KNOWN_ISSUES.md").is_file() and "~ BACK 要退回 5.1.0" in out, out[-700:])
            else:
                code, out = b3b_run({}, "rollback", "--to", tools, "--version", "5.1.0", "--execute")
                now = {p.name: p.read_bytes() for p in tools.glob("*.py")}
                check(f"b3b {where}: one command back, file by file", code == 0 and "ROLLBACK: DONE version=5.1.0" in out and now == before, out[-700:])
            check(f"b3b {where} {way}: no lock and no half copy left", not [p.name for p in tools.parent.iterdir() if "lock" in p.name or "staging" in p.name])
            check(f"b3b {where} {way}: the project's own check is there", (tools / "local_checks" / "mine.py").is_file())


def test_b3b_a_living_install_is_left_alone(tmp):
    """KI-422: only the lock of a program that is gone is taken over; without a note whose it is, it is BUSY as in 5.1.0."""
    repo, tools, old, new = b3b_project(tmp / "alive")
    lock, up = tools.parent / "tools.install.lock", ("install", "--rules", new, "--to", tools, "--execute")
    runtime = load_tool_240("_runtime")
    notes = {"this program": {"pid": os.getpid(), "created": runtime.process_created(os.getpid())}, "nobody's": None}

    def wrong(swaps):
        out = []
        for name, note in notes.items():
            lock.mkdir(exist_ok=True)
            if note:
                (lock / "owner.json").write_text(json.dumps(note), encoding="utf-8")
            for command in (up, ("rollback", "--to", tools, "--version", "5.1.0", "--execute")):
                said = b3b_run(swaps, *command)
                if said[0] != 1 or ": BUSY" not in said[1] or b3b_version(tools) != "5.1.0":
                    out.append(f"{name} {command[0]}: {said[1][-200:]}")
            shutil.rmtree(lock, ignore_errors=True)
        return out
    check("b3b a run that goes on is waited for", not wrong({}), str(wrong({})))
    killed("b3b the owner of the lock is asked whether he lives", wrong(
        {'    if not note or neighbour("_runtime").owner_alive(note.get("pid"), note.get("created")):': "    if not note:"}))


def b3b_book(repo, *grants):
    folder = repo / ".git" / "dw-consents"
    f502_write(folder, {"chat.json": json.dumps({"session": "chat", "places": [str(folder)], "log": [], "read": {}, "grants": [
        dict({"id": f"G-{n}", "state": "open", "action": {"text": text}, "message": {"id": "message-1"}}, **more) for n, (text, more) in enumerate(grants, 1)]})})
    return folder / "chat.json"


def test_b3b_back_to_510(tmp):
    """KI-422, X-57: rollback: the hooks still run, new records stay, a lasting yes is stopped, the project's files are as they were."""
    repo, tools, old, new = b3b_project(tmp / "back")
    code, out = b3b_run({}, "install", "--rules", new, "--to", tools, "--execute")
    check("b3b back: 6.0.0 is in", code == 0 and b3b_version(tools) == "6.0.0", out[-500:])
    settings, book = b3b_settings(repo, tools), b3b_book(repo, ("git push origin main", {"always": True}), ("git push origin dev", {}))
    f502_write(repo, {"DIRECTOR/REQUESTS.md": "# r\n", "DIRECTOR/orders/WO-7.md": "DW_RULES: 6.0.0\n"})
    texts = {p: p.read_bytes() for p in repo.rglob("*.md")} | {repo / "DIRECTOR/director_work.json": (repo / "DIRECTOR/director_work.json").read_bytes()}
    texts.pop(tools.parent / "UPGRADES.md")
    before = settings.read_bytes()
    code, out = b3b_run({}, "rollback", "--to", tools)
    check("b3b back: a dry run first, nothing changed", code == 0 and "ROLLBACK: DRY_RUN version=5.1.0" in out and settings.read_bytes() == before
          and b3b_version(tools) == "6.0.0" and "WOULD_STOP 1" in out, out[-900:])
    for cut, swaps in {"": {}, "before the swap": {'        done = f"ROLLBACK: DONE version={version} to={to} (the': f'        {B3B_END}\n        done = f"ROLLBACK: DONE version={{version}} to={{to}} (the'},
                       "after the swap": {"        problems = 0\n        for tree in trees:": f"        {B3B_END}\n        problems = 0\n        for tree in trees:"}}.items():
        if cut:  # up again, then cut off on the way back
            b3b_run({}, "install", "--rules", new, "--to", tools, "--execute")
            b3b_settings(repo, tools)
            b3b_book(repo, ("git push origin main", {"always": True}), ("git push origin dev", {}))
            code, out = b3b_run(swaps, "rollback", "--to", tools, "--execute")
            check(f"b3b back, cut off {cut}: the program is gone", code == 9, out[-300:])
            data = json.loads(settings.read_text(encoding="utf-8"))
            files = re.findall(r"tools/(\w+\.py)", json.dumps(data["hooks"]))
            check(f"b3b back, cut off {cut}: every hook has its file", files and all((tools / f).is_file() for f in files), str(files))
        code, out = b3b_run({}, "rollback", "--to", tools, "--execute")
        name = f"b3b back{f', cut off {cut}' if cut else ''}"
        check(f"{name}: done", code == 0 and "ROLLBACK: DONE version=5.1.0" in out and b3b_version(tools) == "5.1.0", out[-900:])
        data = json.loads(settings.read_text(encoding="utf-8"))
        commands = [h["command"] for rows in data["hooks"].values() for e in rows for h in e["hooks"]]
        check(f"{name}: no hook on a file 5.1.0 does not have, the project's own hooks kept", "safe_hook_guard" not in str(commands) and "poll_hint" not in str(commands)
              and any("/hook_guard.py" in c and "--profile director" in c for c in commands) and commands.count("python mine.py") == 2, str(commands))
        check(f"{name}: permissions as they were", data["permissions"] == {"allow": ["Bash(ls:*)"]})
        states = [g["state"] for g in json.loads(book.read_text(encoding="utf-8"))["grants"]]
        check(f"{name}: the lasting yes is stopped, its record stays", states == ["停用", "open"], str(states))
        check(f"{name}: no file of the project changed", not [p.name for p, data in texts.items() if p.read_bytes() != data])
    check("b3b back: what 5.1.0 does not read is named", all(w in out for w in ("REQUESTS.md", "UPGRADES.md", "WO-7.md")), out[-900:])
    code, out = b3b_run({}, "rollback", "--to", tools, "--version", "5.1.0", "--execute")
    check("b3b back: a second time changes nothing", code == 0 and b3b_version(tools) == "5.1.0" and "were back already" in out, out[-500:])
    code, out = b3b_run({}, "install", "--rules", new, "--to", tools, "--execute")
    check("b3b up again: it says which yes was stopped", "~ CONSENT_STOPPED 1" in out and "git push origin main" in out, out[-900:])
    empty = tmp / "none" / "tools"
    f502_write(empty, {"INSTALL_MANIFEST.json": '{"schema": "dw-install/1", "version": "6.0.0", "files": []}'})
    code, out = b3b_run({}, "rollback", "--to", empty, "--execute")
    check("b3b back: without a backup it says what to give", code == 2 and "--rules" in out and "ROLLBACK: FAIL" in out, out)


def test_b3b_back_is_tested(tmp):
    """KI-422: with one step of the rollback taken out, the project is worse off, and the test sees it."""
    consent = load_tool_240("consent")
    repo = repo_502(tmp / "steps")
    tools = repo / "DIRECTOR" / "tools"
    f502_write(tools, {"hook_guard.py": "", "safe_hook_guard.py": "", "poll_hint.py": ""})
    path = TOOLS / "install.py"

    def wrong(module):
        settings, book = b3b_settings(repo, tools), b3b_book(repo, ("git push origin main", {"always": True}))
        for tree in module.wired(tools):
            module.settings_back(tools, tree, lambda name: name == "hook_guard.py", True)
        text = settings.read_text(encoding="utf-8")
        return "safe_hook_guard" in text or "poll_hint" in text or "mine.py" not in text or '"/hook_guard' in text
    check("b3b the settings go back", not wrong(mutant(path, [], "b3b_back")))
    killed("b3b the guard's command", wrong(mutant(path, [('"safe_hook_guard.py", "hook_guard.py")\n                swaps', '"x", "y")\n                swaps')], "b3b_g")))
    killed("b3b a hook without its file", wrong(mutant(path, [('entry["hooks"] = [h for h in entry["hooks"] if h is not hook]', "pass")], "b3b_h")))
    for spelled in (f'python "{tools.as_posix()}/safe_hook_guard.py"', 'python "$CLAUDE_PROJECT_DIR/DIRECTOR/tools/safe_hook_guard.py"', "python ${CLAUDE_PROJECT_DIR}/DIRECTOR/tools/safe_hook_guard.py",
                    "python DIRECTOR/tools/safe_hook_guard.py", 'python "$CLAUDE_PROJECT_DIR"/DIRECTOR/tools/safe_hook_guard.py'):
        check(f"b3b the tools folder is known however it is written: {spelled[:40]}", load_tool_240("install").script_in(spelled, tools, repo) == "safe_hook_guard.py")
    for spelled in ("python other/DIRECTOR/tools/safe_hook_guard.py", "python mine.py"):
        check(f"b3b another folder is not ours: {spelled}", load_tool_240("install").script_in(spelled, tools, repo) is None)
    install = load_tool_240("install")
    f502_write(repo, {".codex/hooks.json": json.dumps({"hooks": {"PreToolUse": [{"command": f'python "{tools}{os.sep}safe_hook_guard.py"'}]}}),
                      ".agents/hooks.json": json.dumps({"command": f"python {tools.as_posix()}/hook_guard.py"})})
    left = install.hooks_left(tools, [repo], lambda name: name == "hook_guard.py")
    check("b3b another platform's hook on a missing file is named", len(left) == 1 and "~ HOOK_LEFT" in left[0] and ".codex/hooks.json runs safe_hook_guard.py" in left[0], str(left))
    b3b_book(repo, ("git push origin main", {"always": True}))
    check("b3b stop_lasting without writing", consent.stop_lasting([repo], "5.1.0", write=False) == ["G-1 git push origin main"] and not consent.stopped([repo]))
    check("b3b stop_lasting", consent.stop_lasting([repo], "5.1.0") == ["G-1 git push origin main"] == consent.stopped([repo]))


def test_b3b_real_510(tmp):
    """X-57 with the real 5.1.0: install, set up, up to this version, set up, back: the hooks answer at every step."""
    held = subprocess.run(["git", "-C", str(TOOLS.parent), "archive", "--format=zip", "v5.1.0"], capture_output=True)
    if held.returncode:
        skip("b3b_real_510", "the tag v5.1.0 is not in this checkout")
        return
    old, repo = tmp / "v510", tmp / "real"
    with zipfile.ZipFile(io.BytesIO(held.stdout)) as pack:
        pack.extractall(old)
    f502_write(repo, {".gitignore": ".claude/settings.local.json\n", "DIRECTOR/DIRECTOR_LOG.md": "# log\n", "DIRECTOR/director_work.json": '{"schema_version": 1, "hooks": true}\n'})
    subprocess.run(["git", "init", "-q", str(repo)], check=True, capture_output=True)
    tools, settings = repo / "DIRECTOR" / "tools", repo / ".claude" / "settings.local.json"
    settings.parent.mkdir()
    settings.write_text('{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "python mine.py"}]}]}}', encoding="utf-8")

    def go(*args):
        done = subprocess.run([sys.executable, "-I", "-X", "utf8", *map(str, args)], capture_output=True, encoding="utf-8", errors="replace", cwd=repo)
        return done.returncode, done.stdout + done.stderr

    def answers(command):
        entries = json.loads(settings.read_text(encoding="utf-8"))["hooks"]["PreToolUse"]
        lines = [h["command"] for e in entries for h in e["hooks"] if "hook_guard.py" in h["command"]]
        return [subprocess.run(line, shell=True, cwd=repo, capture_output=True, encoding="utf-8", errors="replace", input=json.dumps(
            {"tool_name": "Bash", "tool_input": {"command": command}, "cwd": str(repo), "session_id": "s", "hook_event_name": "PreToolUse"})).returncode for line in lines]
    code, out = go(old / "tools/install.py", "install", "--rules", old, "--to", tools, "--execute")
    code2, out2 = go(tools / "setup_project_settings.py", "--repo", repo, "--config", repo / "DIRECTOR/director_work.json", "--guard-profile", "director", "--apply")
    check("b3b real: 5.1.0 is in and set up", code == code2 == 0 and answers("ls") == [0], out[-400:] + out2[-600:])
    window = json.loads(settings.read_text(encoding="utf-8"))["autoCompactWindow"]
    code, out = go(TOOLS / "install.py", "install", "--rules", TOOLS.parent, "--to", tools, "--execute")
    check("b3b real: up, and the hooks answer before the settings are written anew", code == 0 and answers("ls") == [0], out[-900:])
    code2, out2 = go(*load_tool_240("install").setup_command(tools, repo)[4:])
    data = json.loads(settings.read_text(encoding="utf-8"))
    check("b3b real: set up", code2 == 0 and "safe_hook_guard.py" in str(data) and answers("ls") == [0] and answers("git push --force origin main") == [2], out2[-900:])
    check("b3b real KI-360: the 250000 of 5.1.0 is asked about, not changed", window == 250000 == data["autoCompactWindow"] and "[window]" in out, out[-1500:])
    code, out = go(TOOLS / "install.py", "rollback", "--to", tools, "--version", "5.1.0", "--execute")
    text = settings.read_text(encoding="utf-8")
    check("b3b real: back, set up by 5.1.0 itself", code == 0 and "written and tested by the old version" in out and answers("ls") == [0]
          and "safe_hook_guard" not in text and "python mine.py" in text and json.loads(text)["autoCompactWindow"] == 250000, out[-1200:])
    code, out = go(tools / "install.py", "check", "--to", tools)
    check("b3b real: every file of 5.1.0 is as it was", code == 0 and "INSTALL_CHECK: PASS" in out and "version=5.1.0" in out, out[-500:])
