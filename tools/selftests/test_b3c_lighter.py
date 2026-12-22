"""6.0.0 乙3c the same answers with less work (KI-387, 389-391, 393, 401, 407)."""


def test_b3c_no_git_is_not_asked(tmp):
    """KI-387: a folder that git has nothing to say about costs no git process; a bare repository is still asked about, and a machine without
    git can hand over a project that is no checkout (B14)."""
    plain, bare = tmp / "b3c_plain" / "sub", tmp / "b3c_bare"
    plain.mkdir(parents=True)
    for name in ("objects", "refs"):
        (bare / name).mkdir(parents=True)
    (bare / "HEAD").write_text("ref: refs/heads/main\n", encoding="utf-8")
    consent, asked = load_tool_240("consent"), []

    def git(call, **kw):
        asked.append(call[2])
        return types.SimpleNamespace(returncode=0, stdout=str(bare).encode("utf-8"))
    consent.subprocess = types.SimpleNamespace(run=git, SubprocessError=subprocess.SubprocessError)
    check("b3c 387 no repository above: git is not started", consent.git_folder(plain) is None and not asked, asked)
    check("b3c 387 a bare repository: git is asked", consent.git_folder(bare) == bare and asked == [str(bare)], asked)
    handoff = load_tool_240("handoff")
    handoff.shutil = types.SimpleNamespace(which=lambda name: None)

    def none(*a, **k):
        raise FileNotFoundError("git")
    handoff.subprocess = types.SimpleNamespace(run=none)
    check("b3c B14 no git and no checkout: nothing to list", handoff.default_repo(plain) == [])
    (plain.parent / ".git").mkdir()
    try:
        said = handoff.default_repo(plain)
    except handoff.Invalid as error:
        said = str(error)
    check("b3c B14 no git, but it is a checkout: said, not read as clean", "did not start" in str(said), said)


def test_b3c_the_repository_is_found_as_git_finds_it(tmp):
    """KI-387: a checkout, a linked worktree and a submodule (.git is a file there) and folders deep inside them: the answer read from the
    files is git's own; so are the remotes and the addresses a push goes to, asked in one call and once for one line."""
    top, tree, inner = tmp / "b3c_repo", tmp / "b3c_tree", tmp / "b3c_inner"
    deep = pathlib.Path("a 夾/b/c")
    git = lambda where, *a: subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "protocol.file.allow=always", *a], cwd=where,  # noqa: E731
                                           check=True, capture_output=True, encoding="utf-8").stdout.strip()
    for folder in (inner, top):
        folder.mkdir()
        git(folder, "init", "-q")
        git(folder, "commit", "-q", "--allow-empty", "-m", "x")
    git(top, "submodule", "add", "-q", inner.as_posix(), "sub")
    git(top, "worktree", "add", "-q", str(tree))
    check("b3c 387 .git is a file in both", (tree / ".git").is_file() and (top / "sub/.git").is_file())
    consent, guard = load_tool_240("consent"), load_tool_240("hook_guard")
    consent.subprocess = types.SimpleNamespace(run=lambda *a, **k: 1 / 0, SubprocessError=subprocess.SubprocessError)
    for where in (top, tree, top / "sub"):
        for folder in (where, where / deep):
            folder.mkdir(parents=True, exist_ok=True)
            asked = git(folder, "rev-parse", "--path-format=absolute", "--git-common-dir")
            found = consent.git_folder(folder)
            check(f"b3c 387 found without git: {folder.relative_to(tmp).as_posix()}", found and os.path.samefile(found, asked), f"{found} {asked}")
    for name, url in (("one", "https://example.invalid/a.git"), ("two", "C" + ":/with space/b (push).git"), ("short", "gh" + ":me/c.git")):
        git(top, "remote", "add", name, url)
    git(top, "remote", "set-url", "--add", "--push", "one", "https://example.invalid/push.git")
    git(top, "remote", "set-url", "--add", "--push", "one", "https://example.invalid/second.git")
    git(top, "config", "url.https://example.invalid/.insteadOf", "gh:")
    git(top, "config", "remote.bare.fetch", "+refs/heads/*:refs/remotes/bare/*")
    names = git(top, "remote").split()
    check("b3c 387 the remotes and where a push goes", guard.push_urls(top) == {n: git(top, "remote", "get-url", "--push", n) for n in names} and len(names) == 4, guard.push_urls(top))
    calls, run_ = [], subprocess.run
    guard.subprocess = types.SimpleNamespace(run=lambda a, *b, **k: calls.append(tuple(a)) or run_(a, *b, **k), **{n: getattr(subprocess, n) for n in (
        "SubprocessError", "TimeoutExpired", "DEVNULL")})
    line = "git push one main && git push one dev"
    ask = lambda: guard.released({"tool_name": "Bash", "tool_input": {"command": line}, "cwd": str(top), "session_id": "x"}, line, "bash")  # noqa: E731
    out = ask()
    check("b3c 387 one line: no question twice, and nothing let through", out[0] == line and calls and len(calls) == len(set(calls)), calls)
    before = len(calls)
    ask()
    check("b3c 387 the next line asks again", len(calls) == 2 * before and not guard.ROUND, calls)


def test_b3c_the_projects_own_wake_margin(tmp):
    """KI-323, 乙3a B5: a project whose user said one minute wakes one minute after the reset, in every tool that works it out; without a line of
    the project that says so DW's two minutes hold."""
    top = tmp / "b3c_margin"
    rule = lambda use, source="CLAUDE.md:2": {"rule": "wake_margin", "use": use, "source": source}  # noqa: E731

    def go(*rows, block=None):
        f502_write(top, {"CLAUDE.md": "# 規則\n額度重置後 1 分鐘就醒。\n", "DIRECTOR/director_work.json": json.dumps(
            {"schema_version": 1, "runtime": {"stop_gate": block or {}}, "project_rules": list(rows)})})
        given = ("--config", top / "DIRECTOR/director_work.json", "--now", "2026-12-04T12:00:00Z")
        gate = run("stop_gate.py", "wake", "--window", "5h", "--reset", "2026-12-04T16:00:00Z", *given, cwd=top)[1]
        plan = run("reset_time.py", "--official", "2026-12-04T16:00:00Z", *given, cwd=top)[1]
        return re.search(r"WAKE_AT: \S+T(\d\d:\d\d)", gate).group(1), re.search(r"wake_at=\S+T(\d\d:\d\d)", plan).group(1), gate + LAST_RUN["stderr"]
    check("b3c margin: one minute, as the user said", go(rule("1"))[:2] == ("16:01", "16:01"), go(rule("1")))
    check("b3c margin: it comes before the number of the settings", go(rule("1 分鐘"), block={"wake_margin_min": 10})[:2] == ("16:01", "16:01"))
    check("b3c margin: no such line in the project: DW's own", go(rule("1", "CLAUDE.md:9"))[:2] == ("16:02", "16:03"))
    found = go(rule("0"))
    check("b3c margin: a number that cannot be is said, not used", found[:2] == ("16:02", "16:03") and "WAKE_MARGIN" in found[2], found)


def test_b3c_a_new_conversation_hears_of_the_handover(tmp):
    """B14 (KI-394): the setup that brings the work state back after a restart also wires the handover check of a new conversation. It says
    what does not match, never fails, says nothing to a subagent, and the way back to 5.1.0, which has no such hook, takes it out."""
    top = tmp / "b3c_new_talk"
    files = {f"DIRECTOR/{n}": f"# {n}\n" for n in ("BRIEF.md", "DECISION_REGISTER.md", "RESUME_STATE.md", "PO_PENDING.md", "DIRECTOR_LOG.md")}
    f502_write(top, {**files, "DIRECTOR/INDEX.md": "\n".join(f"- `{n.split('/')[1]}`" for n in files) + "\n", "DIRECTOR/director_work.json": '{"schema_version": 1}',
                     ".gitignore": ".claude/settings.local.json\n"})
    subprocess.run(["git", "init", "-q", str(top)], check=True)
    setup = ("setup_project_settings.py", "--repo", top, "--resume-inject", "DIRECTOR/RESUME_STATE.md")
    code, out = run(*setup, "--apply")
    settings = top / ".claude/settings.local.json"
    if not settings.is_file():
        return check("b3c B14 wired and tried by the setup", False, out)
    entries = json.loads(settings.read_text(encoding="utf-8"))["hooks"]["SessionStart"]
    check("b3c B14 wired and tried by the setup", code == 0 and "handoff=0" in out and [e["matcher"] for e in entries] == ["resume|compact", "startup|clear"], out + json.dumps(entries))
    check("b3c B14 a second run finds it in place", run(*setup)[0] == 0)
    command = shlex.split(entries[1]["hooks"][0]["command"])
    ask = lambda text: subprocess.run(command, input=text, capture_output=True, encoding="utf-8", cwd=top)  # noqa: E731
    talk = lambda who, **more: ask(json.dumps({"hook_event_name": "SessionStart", "source": "startup", "session_id": who, **more}))  # noqa: E731
    first = talk("a")
    check("b3c B14 no handover: nothing is said", first.returncode == 0 and first.stdout.strip() == "", first.stdout + first.stderr)
    run("handoff.py", "export", "--director", top / "DIRECTOR")
    (top / "DIRECTOR/DIRECTOR_LOG.md").write_text("# changed after the export\n", encoding="utf-8")
    check("b3c B14 a subagent hears nothing", talk("b", agent_id="x").stdout.strip() == "")
    second = talk("b")
    check("b3c B14 another conversation hears what does not match, and starts", second.returncode == 0 and "換了人接手" in second.stdout and "STALE" in second.stdout, second.stdout + second.stderr)
    broken = ask("[not json")
    check("b3c B14 a broken input stops nothing", broken.returncode == 0 and "沒跑成" in broken.stdout, broken.stdout + broken.stderr)
    install = load_tool_240("install")
    install.settings_back(TOOLS, top, lambda name: name != "handoff.py", True)
    left = json.loads(settings.read_text(encoding="utf-8"))["hooks"]["SessionStart"]
    check("b3c B14 the way back takes only this one out", [e["matcher"] for e in left] == ["resume|compact"], left)


def test_b3c_usage_is_counted_one_way(tmp):
    """KI-389: usage_report.py and usage_mix.py give the same number of calls and tokens for a session that was forked (its lines are copied into a
    second file) and for a call written on two lines with different numbers."""
    folder = tmp / "b3c_usage" / "proj"
    folder.mkdir(parents=True)

    def line(n, out, tool=None, call=None):
        content = [{"type": "tool_use", "id": f"t{n}", "name": "Read", "input": {"file_path": "a"}}] if tool else [{"type": "text", "text": "x"}]
        return json.dumps({"type": "assistant", "uuid": f"u{n}{out}", "timestamp": f"2026-12-01T10:0{n}:00Z", "message": {"id": call or f"m{n}",
                          "model": "claude-x", "content": content, "usage": {"input_tokens": 10, "cache_read_input_tokens": 1000, "output_tokens": out}}})
    result = json.dumps({"type": "user", "timestamp": "2026-12-01T10:01:30Z", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "12345"}]}})
    pressed = json.dumps({"type": "system", "subtype": "compact_boundary", "uuid": "c1", "timestamp": "2026-12-01T10:01:40Z"})
    shared = [line(1, 5), line(1, 70, tool=True), result, pressed]
    (folder / "a.jsonl").write_text("\n".join([*shared, line(2, 7)]) + "\n", encoding="utf-8")
    (folder / "b.jsonl").write_text("\n".join([*shared, line(3, 11)]) + "\n", encoding="utf-8")
    saved = tmp / "b3c_usage" / "out.json"
    code, out = run("usage_report.py", "--root", folder.parent, "--project-dir", "proj", "--json-out", saved)
    got = json.loads(saved.read_text(encoding="utf-8")) if code == 0 else {"totals": {}}
    check("b3c usage: a forked session's calls count once, each with its largest numbers", got["totals"] == {
        "calls": 3, "input": 30, "cache_read": 3000, "cache_create": 0, "output": 88}, out[:600])
    check("b3c usage: so do its tool call, result and compaction", (got.get("tool_calls"), got.get("tool_result_chars"), got.get("compactions"))
          == ({"Read": 1}, {"Read": 5}, 1), out[-600:])
    mix, seen, calls = load_tool_240("usage_mix"), set(), []
    pats = mix.load_patterns()[0]
    for path in sorted(folder.glob("*.jsonl")):
        calls += mix.read_calls(path, pats, seen=seen)[0]
    check("b3c usage: usage_mix.py counts the same", (len(calls), sum(c["ctx"] for c in calls)) == (3, 3030), calls)
