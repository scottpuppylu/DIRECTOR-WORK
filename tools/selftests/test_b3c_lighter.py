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
