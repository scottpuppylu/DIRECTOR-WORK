"""Makes tests/data/questions.json: the questions of the selftest of 6.2.0 for the tools that became `dw install` / `dw health`, with the answers the Python of 6.2.0
gives to them now. Run again only when a question is added:   python -I -X utf8 rust/care/tests/make_questions.py
tests/parity.rs puts the same questions to dw (no Python). {repo} in a word: the folder of the repository of that question; {out}: a folder beside it; <C>: a drive of Windows.
Where the selftest looks at a sentence, the question here looks at the state of each file and the exit code. "changed": an answer that is another one on purpose, and why."""
import datetime, importlib.util, json, os, pathlib, random, re, subprocess, sys, tempfile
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
HOOKS = ['"<C>/Python/python.exe" -I -X utf8 "{repo}/a b/tool.py" --x', "python '{repo}/it'\\''s/lost.py'", "python tools/x.py", 'python "$CLAUDE_PROJECT_DIR/h/y.py"', 'python "${CLAUDE_PROJECT_DIR}/h/y.py" "z/w.py"',
         "python $OTHER/x.py", "python ~/x.py", "python <PATH>/x.py", 'python "%CLAUDE_PROJECT_DIR%/p.py"', "node x.js", "python -m x", "sh -c 'echo py'", "python a.py b.py", "python x.pyw", "echo .py",
         'python -c "import runpy" "q/r.py"', "& '<C>\\Python\\python.exe' '-I' '{repo}/s t/u.py'", 'python --log="l/m.py" n.py', "python tools\\back\\slash.py" if NT else "python tools/back.py"]


def scripts(line, tmp, doctor):
    root = tmp / "a repo"; root.mkdir(exist_ok=True); line = line.replace("{repo}", root.as_posix()).replace("<C>", "C:")
    got = doctor.missing_hook_scripts([("local", {"hooks": {"Stop": [{"hooks": [{"type": "command", "command": line}]}]}})], root)
    return sorted({pathlib.Path(p).as_posix().replace(root.as_posix(), "{repo}") for *_, p in got})


# --- resume_archive.py: files put together from the kinds of lines there are; "more N OUT" makes N of them in a file of its own, to compare more than stand in the repository
def papers(count):
    tool, pick = load("resume_archive"), random.Random(700)
    day = lambda: pick.choice(["2026-12-{:02d}", "2026/12/{}", "202612{:02d}", "2026.11.{}", "(2026-12-{:02d} 10:{:02d})", "2026-13-{:02d}", "12-{:02d}", "x2026-10-{:02d}5"]).format(pick.randint(1, 28), pick.randint(10, 59))  # noqa: E731
    done = lambda: pick.choice(["[x] ", "DONE ", "DONE: ", "[X]", "DONEx ", "", "", "done ", "**DONE** ", "[ ] "])  # noqa: E731
    word = lambda: pick.choice(["built the field", "待辦: ask", "TODO later", "修好了護網 | 三題", "OPEN question", "ordinary", "blocked by rain", "現況不明", "UPDATED: 2026-12-30"])  # noqa: E731
    out, rows_ = [], "".join(f"- [x] 2026-12-{d} part\n" for d in range(10, 14))
    # the ones by hand: each rule alone
    hand = [f"A: b\n\n## Log\n{rows_}- [x] no day at all\n", f"A: b\n\n## Log\n- [x] no day at all\n\n{rows_}", f"A: b\n\n## Log\nUPDATED: 2026-12-30\n{rows_}", f"A: b\n\n## Log\n{rows_}\n  UPDATED: 2026-12-30\n- [x] 2026-10-01 old\n\n{rows_}", f"A: b\n\n## 待辦\n{rows_}\n## Log\n{rows_}", f"{rows_}\n{rows_}", f"# T\n{rows_}"]
    for n in range(count):
        end = pick.choice(["\n", "\n", "\n", "\r\n"]); rows = []
        if pick.random() < .7:
            for key in ("PROGRESS", "DOING", "NEXT_STEP", "COMMS"):
                old = pick.choice([0, 1, 4, 6]); start = pick.randint(8, 28)
                rows.append(f"{key}: now" + "".join(f" Before: ({pick.choice(['2026-', ''])}12-{max(1, start - i) if pick.random() < .97 else 30:02d} 10:00) state {i}" if pick.random() < .97 else " Before: " for i in range(old)))
            if pick.random() < .6: rows.append("")
        for _ in range(pick.randint(0, 5)):
            if pick.random() < .6: rows += [pick.choice(["## ", "# ", "### ", "#"]) + pick.choice(["Log", "未結", "DONE", "2026-12-01 DONE", "Open points", "[x] old"]), *([""] if pick.random() < .5 else [])]
            for _ in range(pick.randint(1, 6)):
                rows.append(pick.choice(["- ", "* ", "1. ", "12) ", "", "> ", "  - "]) + pick.choice([done() + day(), day() + " " + done(), day() + ": " + done(), done()]) + " " + word())
                if pick.random() < .3: rows.append("  more of it " + pick.choice([day(), word()]))
            if pick.random() < .8: rows.append("")
        if pick.random() < .1: rows.append("> RESUME_ARCHIVED: x | 2026-12-01 | RESUME_HISTORY_20261201.md | sha256=0")
        text = end.join(rows) + (end if pick.random() < .9 else "")
        if n < len(hand): text = hand[n]
        q = {"text": text, "keep": pick.choice([1, 2, 3, 10]), "done": [[a, a + pick.randint(0, 2)] for a in pick.sample(range(1, 30), pick.choice([0, 0, 2]))], "rule": pick.choice(["", "", "", "", "off", "ordinary、field"])}
        if n < len(hand): q.update(keep=2, done=[], rule="")
        set_ = dict(tool.size_tool().resume_settings({}, []), keep_recent=q["keep"], archive_done=(q["rule"] == "off", [] if q["rule"] in ("", "off") else q["rule"].split("、")))
        if q["rule"] == "off": set_["archive_done"] = (True, ["off"])
        got = tool.plan(text.encode(), set_, datetime.date(2027, 1, 2), [], [tuple(d) for d in q["done"]])
        out.append({**q, "answer": {"text": got["new_text"], "moved": [[u["start"], u["end"]] for u in got["moved"]], "ask": [[u["start"], u["end"]] for u in got["units"] if u.get("ask")]}})
    return out


# --- stop_gate.py wake: the two lines; what stands behind local= belongs to the computer and is cut off
def wakes():
    gate, now = load("stop_gate"), datetime.datetime(2027, 1, 2, 1, 0, tzinfo=datetime.timezone.utc)
    values = ["2027-01-02T05:00:00Z", "2027-01-02T13:00:00+08:00", "2027-01-02T13:00+08:00", "2027-01-02 05:00Z", "1798876800", "1798876800000", "1798876800123", "2027-01-02T00:59:59Z", "2027-01-02T01:00:00Z", "0", "", "UNKNOWN", "soon", "2027-02-30T05:00Z",
              "2027-01-02T05:00:00.5Z", "2027-01-08T10:00:00-05:00", "99"]
    return [{"value": v, "margin": m, "answer": [re.sub(r" local=\S+", "", x) for x in gate.wake_lines("5h", v, now, m)]} for v in values for m in (2, 3)]


def main():
    if sys.argv[1:2] == ["more"]:
        pathlib.Path(sys.argv[3]).write_text(json.dumps({"tidy": papers(int(sys.argv[2]))}, ensure_ascii=False), encoding="utf-8", newline="\n"); return
    doctor, out = load("doctor"), {"hide": [], "scripts": [], "tidy": papers(60), "wake": wakes()}
    for q in HIDE:
        if q.get("only") == "nt" and not NT: continue
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t: out["hide"].append({**q, "answer": hide(q, pathlib.Path(t))})
    with tempfile.TemporaryDirectory() as t: out["scripts"] = [{"line": h, "answer": scripts(h, pathlib.Path(t), doctor)} for h in HOOKS]
    (HERE / "data").mkdir(exist_ok=True); (HERE / "data/questions.json").write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    print("questions:", {k: len(v) for k, v in out.items()}, "runs", sum(len(q["runs"]) for q in out["hide"]), "moved", sum(len(q["answer"]["moved"]) for q in out["tidy"]))


main()
