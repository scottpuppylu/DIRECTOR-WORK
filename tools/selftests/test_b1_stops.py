"""6.0.0: the right things stop, normal work does not: real examples and one bad twin for each."""


def b1_hook(folder, tool, given, *more, profile="director", mode="remind", **call):
    """(does it stop, what was said) of the installed hook for one call in FOLDER."""
    call = dict({"hook_event_name": "PreToolUse", "session_id": "b1-session-1", "tool_name": tool, "tool_input": given, "cwd": str(folder)}, **call)
    code, out = f520_hook("hook_guard.py", call, "--profile", profile, "--mode", mode, *more)
    return code == 2, out


def test_b1_error_action_is_no_file(tmp):
    """`-ErrorAction SilentlyContinue`: the value is no path. As a destination it hid the file that was written."""
    guard = load_tool_240("hook_guard")

    def writes(line):
        return [w for n, r in guard.simple_commands(line, "powershell") for w in guard.written_words(n, r, str(tmp))]
    for line, want in (("Copy-Item a.txt b.txt -ErrorAction SilentlyContinue", ["b.txt"]), ("Copy-Item -ErrorAction Stop a.txt b.txt", ["b.txt"]),
                       ("copy a.txt b.txt -ea 0", ["b.txt"]), ("Move-Item a.txt b.txt -WarningAction Ignore -Force", ["a.txt", "b.txt"]),
                       ("Set-Content b.txt x -Encoding utf8 -ErrorAction SilentlyContinue", ["b.txt"]),
                       ("New-Item -ErrorAction SilentlyContinue -ItemType Directory b", ["b"]), ("Copy-Item a.txt b.txt -ErrorVar x", ["b.txt"])):
        got = writes(line)
        check(f"b1 ps: {line}", got == want, got)
    code, out = f520_hook("hook_guard.py", {"hook_event_name": "PreToolUse", "session_id": "b1-session-1", "tool_name": "PowerShell", "cwd": str(tmp),
                                            "tool_input": {"command": "Copy-Item new.py ~/.claude/dw/tools/hook_guard.py -ErrorAction SilentlyContinue"}},
                          "--profile", "worker", "--mode", "block")
    check("b1 ps: the guard's own file is still seen behind -ErrorAction", code == 2, out)


def test_b1_what_goes_with_a_repo(tmp):
    """KI-376: a folder that holds a .git folder. Two worktrees stood on one of those once, and its commits were nowhere else."""
    scope, guard = load_tool_240("check_scope"), load_tool_240("hook_guard")
    origin, base, _ = rel_origin(tmp, "b1_376")
    (base / "all").mkdir()
    clean = rel_clone(origin, base / "all" / "clean")
    plain = base / "plain"
    plain.mkdir()
    check("b1 376: a clean pushed clone and a plain folder bring no line", scope.repo_note(clean) is None and scope.repo_note(plain) is None, scope.repo_note(clean))
    rel_git(clean, "worktree", "add", "-q", "-b", "inside", str(base / "all" / "inside"))
    check("b1 376: a worktree that goes with it is no loss elsewhere", "工作夾" not in str(scope.repo_note(base / "all")), scope.repo_note(base / "all"))
    rel_git(clean, "worktree", "add", "-q", "-b", "side", str(base / "side"))
    rel_commit(clean, "1.1.0")
    rel_write(clean / "a.txt", "changed\n")
    note = str(scope.repo_note(base / "all"))
    check("b1 376: worktrees elsewhere, commits and changes are named", all(w in note for w in ("1 個工作夾", "side", "1 個提交沒推", "release 1.1.0", "沒提交的修改")), note)
    call = {"session_id": "s1", "cwd": str(base), "tool_name": "Bash", "tool_input": {}}
    notes = " ".join(guard.released(call, "rm -r all", "bash", data=guard.load_rules(str(TOOLS / "guard_rules.json")))[2])
    check("b1 376: the first try says it", "1 個提交沒推" in notes, notes)
