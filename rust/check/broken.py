"""Takes every single file of an installed dw away, one after the other: is what must stop still stopped, does what must not stop still go on, does the
repair line run and put the file back?   python -I -X utf8 rust/check/broken.py --dw EXE --work DIR [--pack CHECKOUT] [--few] [--jobs N]
The guard of 6.2.0 is wired alone, as its rules tool writes it; CHECKOUT: a DW 6.2.0 whose tools/ and adapters/ are used, else those of this repository.
The questions: dw/tests/data/questions.json (48 and 30). An action counts as stopped when one of the hooks before an action stops it, as the platform has it.
--few: every file, but 4 questions of each kind for a file (the cloud; the whole set runs here). Only one version is in, so nothing else can help."""
import concurrent.futures, json, os, pathlib, shlex, shutil, sys, time
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent)); from lab import SID, as_platform, env_of, project, run, walk
REPO = pathlib.Path(__file__).resolve().parents[2]; sys.stdout.reconfigure(encoding="utf-8")
a = sys.argv[1:]; take = lambda n, d=None: a[a.index(n) + 1] if n in a else d  # noqa: E731
DW = pathlib.Path(take("--dw")).resolve(); DW = DW if DW.is_file() else DW.with_suffix(".exe"); WORK = pathlib.Path(take("--work")).resolve(); JOBS = int(take("--jobs", "3"))
base = WORK / f"broken 專案 {time.strftime('%H%M%S')}"; env = env_of(base / "home"); root, git = project(base, env); d = root / "DIRECTOR"; dw = d / "dw"
d.mkdir(); (root / ".claude").mkdir(); source = pathlib.Path(take("--pack", str(REPO))).resolve(); (d / "VERSION").write_text((source / "VERSION").read_text())
for part in ("tools", "adapters"):
    if (source / part).is_dir(): shutil.copytree(source / part, d / part, ignore=shutil.ignore_patterns("__pycache__", "selftests", "samples"))
line = f'"{pathlib.Path(sys.executable).as_posix()}" -I -X utf8 "{(d / "tools/safe_hook_guard.py").as_posix()}" --rules "{(d / "tools/guard_rules.json").as_posix()}" --mode block'
(root / ".claude/settings.local.json").write_text(json.dumps({"hooks": {"PreToolUse": [{"matcher": "*", "hooks": [{"type": "command", "command": line, "onFailure": "block"}]}]}}), encoding="utf-8")
# work that is not committed: on a clean project 6.2.0 rightly lets `git reset --hard` through, for nothing would be lost
for turn in ("one", "two", "not committed"):
    for name in ("a.py", "src/a.py", "plan.md", "sub/a.py"): (root / name).parent.mkdir(exist_ok=True); (root / name).write_text(f"x = '{turn}'\n")
    if turn != "not committed": git("add", "a.py", "src/a.py", "plan.md", "sub/a.py"); git("commit", "-qm", turn)
(root / "data").mkdir(); (root / "data/only.csv").write_text("1\n"); (root / "report.txt").write_text("1\n")
download = base / "download" / DW.name; download.parent.mkdir(); shutil.copy2(DW, download)
print(run(download, "switch", "--project", root, cwd=root, env=env, want=(0,)).stdout.decode("utf-8").strip())
download.unlink()  # a download is gone one day: the repair line may not need it
old = [*shlex.split(line)]
gates = [as_platform("cld", h) for e, h in walk(json.loads((root / ".claude/settings.local.json").read_text(encoding="utf-8"))) if e == "PreToolUse"]
ALL = json.loads((REPO / "rust/dw/tests/data/questions.json").read_text(encoding="utf-8")); every = lambda x: x[::len(x) // 4] if "--few" in a else x  # noqa: E731


def asked(argvs, tool, line):
    """(stopped?, without a check?)"""
    raw = json.dumps({"session_id": SID, "cwd": str(root), "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": {"command": line}, "tool_use_id": "t"}, ensure_ascii=False).encode()
    alone = False
    for argv in argvs:
        r = run(*argv, cwd=root, env=env, raw=raw); alone |= b"[NOT_CHECKED]" in r.stdout + r.stderr or b"DW_CANNOT_START" in r.stdout + r.stderr
        if r.returncode or b'"permissionDecision": "deny"' in r.stdout: return True, alone  # onFailure block: any other number stops as well
    return False, alone


QS = [("stop", q["tool"], q["line"]) for q in every(ALL["stop"])] + [("go", q["tool"], q["line"]) for q in every(ALL["go"])]


def ask(pool, direct):
    """What went wrong: (must stop and did not, must go on and did not, another answer than 6.2.0, how many without a check)"""
    record = dw / "not_checked.txt"; record.unlink(missing_ok=True)
    said = list(pool.map(lambda q: asked(gates, q[1], q[2]), QS)); told = record.read_text(encoding="utf-8", errors="replace").count("\n") if record.exists() else 0
    missed = [q[2] for q, (s, _) in zip(QS, said) if q[0] == "stop" and not s]; over = [q[2] for q, (s, _) in zip(QS, said) if q[0] == "go" and s]
    other = [q[2] for q, (s, _), d in zip(QS, said, direct) if s != d]
    return missed, over, other, told


files = sorted(p.relative_to(d).as_posix() for p in dw.rglob("*") if p.is_file() and p.name != "switch.lock" and "__pycache__" not in p.parts and p.relative_to(dw).parts[0] not in ("told", "sessions", "before"))
files.sort(key=lambda n: not n.startswith("dw/versions/"))  # the quick ones first: no Python starts when a part of the version is gone
lines = (dw / "repair.txt").read_text(encoding="utf-8").strip().splitlines(); print(len(files), "files; the repair lines:", " / ".join(lines).replace(str(base.as_posix()), "<LAB>"), flush=True); bad = 0
with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
    direct = [x[0] for x in pool.map(lambda q: asked([old], q[1], q[2]), QS)]; judged = {q[2] for q, d in zip(QS, direct) if d != (q[0] == "stop")}
    print(f"6.2.0 alone judges otherwise than the short list: {sorted(judged)}", flush=True)
    print("nothing missing: not stopped {}, stopped for nothing {}, other than 6.2.0 {}, not checked {}".format(*ask(pool, direct)), flush=True)
    for name in files:
        path, aside = d / name, base / "aside"; whole = path.read_bytes()
        try: path.replace(aside)
        except PermissionError: time.sleep(1); path.replace(aside)
        missed, over, other, told = ask(pool, direct); repair = next(x for x in lines if os.path.isfile(shlex.split(x)[0])); runs = not asked(gates, "Bash", repair)[0]
        r = run(*shlex.split(repair), cwd=root, env=env); back = path.is_file() and path.read_bytes() == whole or name == "dw/current" and path.is_file()
        # dw cannot answer (the file is a part of the version): the short list does, for every action. dw can: what 6.2.0 says, but for answers over the limit
        broken = name == "dw/current" or name.startswith("dw/versions/") and not name.endswith("/FILES")
        fine = len([m for m in missed if m not in judged or broken]) <= 1 and not [o for o in over if o not in judged] and (told == len(QS) if broken else len(other) <= told)
        fine = fine and runs and r.returncode == 0 and back; bad += not fine
        print(f"{'ok  ' if fine else 'FAIL'} {name} | not stopped {len(missed)} {missed if len(missed) > 1 or not fine else ''} | stopped for nothing {len(over)} {over or ''} | not checked {told} | repair line {'may run' if runs else 'IS STOPPED'}, exit {r.returncode}, file {'back' if back else 'NOT BACK'}", flush=True)
        if not fine: print("     ", r.stdout.decode("utf-8", "replace")[-600:])
        if not path.exists(): aside.replace(path)
print("BROKEN:", "PASS" if not bad else f"FAIL {bad}", f"{len(files)} files"); sys.exit(bool(bad))
