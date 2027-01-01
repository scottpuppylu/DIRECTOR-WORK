"""Makes tests/data/questions.json: the questions of the selftest of 6.2.0 for the tools that became `dw install` / `dw health`, with the answers the Python of 6.2.0
gives to them now. Run again only when a question is added:   python -I -X utf8 rust/care/tests/make_questions.py
tests/parity.rs puts the same questions to dw (no Python). {repo} in a word: the folder of the repository of that question; {out}: a folder beside it.
Where the selftest looks at a sentence, the question here looks at the state of each file and the exit code. "changed": an answer that is another one on purpose, and why."""
import importlib.util, json, os, pathlib, re, subprocess, sys, tempfile
HERE = pathlib.Path(__file__).resolve().parent; TOOLS = HERE.parents[2] / "tools"
NT = os.name == "nt"


def load(name):
    spec = importlib.util.spec_from_file_location(name, TOOLS / f"{name}.py"); m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m); return m


# --- bootstrap_repo.py: files: what is there; tracked: committed; runs: one after the other on the same repository
S = ".claude/settings.local.json"
HIDE = [
    {"name": "300: check, run, rerun, check", "runs": [{"check": 1}, {}, {}, {"check": 1}]},
    {"name": "300: from a linked worktree", "worktree": 1, "runs": [{"at": "{wt}", "check": 1}, {"at": "{wt}"}, {}, {"at": "{wt}", "check": 1}]},
    {"name": "300: an old last line without a line end", "exclude": "keep-me", "runs": [{"add": ["CLAUDE.local.md"]}, {"add": ["CLAUDE.local.md"]}]},
    *({"name": f"300: {bad!r} is no file to hide", "runs": [{"add": [bad]}]} for bad in ("", "!x", "# x", "a\nb")),
    {"name": "300: a tracked file", "files": {"tracked.local": "x\n"}, "tracked": ["tracked.local"], "runs": [{"add": ["tracked.local"]}]},
    {"name": "300: a .gitignore that takes it back", "files": {".gitignore": "!reincluded.local\n"}, "tracked": [".gitignore"], "runs": [{"add": ["reincluded.local"]}, {"add": ["reincluded.local"]}]},
    {"name": "sub 300: from a folder below", "files": {"a/b/x": ""}, "runs": [{"at": "{repo}/a/b"}, {"at": "{repo}/a/b"}]},
    {"name": "r3: DIRECTOR/ is tracked", "files": {"DIRECTOR/BRIEF.md": "x\n"}, "tracked": ["DIRECTOR/BRIEF.md"], "runs": [{}]},
    {"name": "r3: DIRECTOR/ ignores itself", "files": {"DIRECTOR/.gitignore": "*\n", "DIRECTOR/RESUME_STATE.md": "x\n"}, "runs": [{"check": 1}, {}]},
    {"name": "B13: a leading slash", "runs": [{"add": ["/.claude/hooks/x.py"]}, {"add": ["/.claude/hooks/x.py"]}]},
    {"name": "B13: a whole path inside", "runs": [{"add": ["{repo}/.claude/hooks/z.py"]}]},
    {"name": "B13: the project itself", "runs": [{"add": ["/"]}]},
    {"name": "B13 Windows: a whole path outside", "only": "nt", "runs": [{"add": ["{out}/x.py"]}]},
    {"name": "B13 Windows: backslashes", "only": "nt", "runs": [{"add": [".claude\\hooks\\y.py"]}]},
    {"name": "B9b: anchored folder", "runs": [{"add": ["/lib/"]}, {"add": ["/lib/"]}]},
    {"name": "ki095: DIRECTOR/ is there", "files": {"DIRECTOR/a.md": "x\n"}, "runs": [{"check": 1}, {}, {}]},
    {"name": "ki095: its own .gitignore stays", "files": {"DIRECTOR/.gitignore": "notes.md\n"}, "runs": [{}]},
    {"name": "ki095: a deeper DIRECTOR/ is seen", "files": {"sub/DIRECTOR/x.txt": "x\n"}, "runs": [{}], "seen": ["sub/DIRECTOR/x.txt"]},
]


def put(root, q):
    root.mkdir(); g = lambda *a: subprocess.run(["git", *a], cwd=root, capture_output=True, check=True)  # noqa: E731
    g("init", "-q", "-b", "main"); g("config", "core.excludesFile", ".git/none")
    for name, text in q.get("files", {}).items(): (root / name).parent.mkdir(parents=True, exist_ok=True); (root / name).write_bytes(text.encode())
    for name in q.get("tracked", []): g("add", "-f", name)
    g("-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "--allow-empty", "-m", "i")
    if "exclude" in q: (root / ".git/info").mkdir(exist_ok=True); (root / ".git/info/exclude").write_bytes(q["exclude"].encode())
    if q.get("worktree"): g("worktree", "add", "-q", str(root.parent / "wt"), "-b", "side")


def hide(q, tmp):
    root = tmp / "a repo"; put(root, q); answers = []
    fill = lambda w: w.replace("{repo}", root.resolve().as_posix()).replace("{wt}", (tmp / "wt").resolve().as_posix()).replace("{out}", (tmp / "out").resolve().as_posix())  # noqa: E731
    for r in q["runs"]:
        done = subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "bootstrap_repo.py"), "--repo", fill(r.get("at", "{repo}")), *(x for w in r.get("add", []) for x in ("--add", fill(w))), *(["--check"] if r.get("check") else [])], capture_output=True, encoding="utf-8")
        rows = dict(re.findall(r"^(OK|DONE|TODO|FAIL) +(.+?): ", done.stdout, re.M) and [(w, s) for s, w in re.findall(r"^(OK|DONE|TODO|FAIL) +(.+?): ", done.stdout, re.M)])
        exclude = (root / ".git/info/exclude").read_text("utf-8") if (root / ".git/info/exclude").is_file() else ""
        answers.append({"fine": done.returncode == 0, "rows": rows, "lines": [x for x in exclude.splitlines() if x and not x.startswith("#")]})
    seen = [n for n in q.get("seen", []) if subprocess.run(["git", "check-ignore", "-q", n], cwd=root).returncode == 1]
    own = root / "DIRECTOR/.gitignore"
    return {"runs": answers, "seen": seen, "own": own.read_text("utf-8") if own.is_file() else None}


# --- doctor.missing_hook_scripts: which files a hook runs (every one of them is missing here)
HOOKS = ['"C:/Python/python.exe" -I -X utf8 "{repo}/a b/tool.py" --x', "python '{repo}/it'\\''s/lost.py'", "python tools/x.py", 'python "$CLAUDE_PROJECT_DIR/h/y.py"', 'python "${CLAUDE_PROJECT_DIR}/h/y.py" "z/w.py"',
         "python $OTHER/x.py", "python ~/x.py", "python <PATH>/x.py", 'python "%CLAUDE_PROJECT_DIR%/p.py"', "node x.js", "python -m x", "sh -c 'echo py'", "python a.py b.py", "python x.pyw", "echo .py",
         'python -c "import runpy" "q/r.py"', "& 'C:\\Python\\python.exe' '-I' '{repo}/s t/u.py'", 'python --log="l/m.py" n.py', "python tools\\back\\slash.py" if NT else "python tools/back.py"]


def scripts(line, tmp, doctor):
    root = tmp / "a repo"; root.mkdir(exist_ok=True); line = line.replace("{repo}", root.as_posix())
    got = doctor.missing_hook_scripts([("local", {"hooks": {"Stop": [{"hooks": [{"type": "command", "command": line}]}]}})], root)
    return sorted({pathlib.Path(p).as_posix().replace(root.as_posix(), "{repo}") for *_, p in got})


def main():
    doctor, out = load("doctor"), {"hide": [], "scripts": []}
    for q in HIDE:
        if q.get("only") == "nt" and not NT: continue
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t: out["hide"].append({**q, "answer": hide(q, pathlib.Path(t))})
    with tempfile.TemporaryDirectory() as t: out["scripts"] = [{"line": h, "answer": scripts(h, pathlib.Path(t), doctor)} for h in HOOKS]
    (HERE / "data").mkdir(exist_ok=True); (HERE / "data/questions.json").write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    print("questions:", {k: len(v) for k, v in out.items()}, "runs", sum(len(q["runs"]) for q in out["hide"]))


main()
