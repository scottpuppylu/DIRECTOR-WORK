"""Ends `dw switch` from outside at many moments: is it always the whole old or the whole new version?  python -I -X utf8 rust/check/killed.py --dw EXE --work DIR --pack CHECKOUT [--times 24]
CHECKOUT: a DW 6.2.0 for Claude Code; every switch goes to a copy of it under a new version number. After each kill: which version the pointer names, whether
every file of it is right, whether the hook of that version stops a forced push and lets `git status` through, and whether the same switch then ends well."""
import json, os, pathlib, shutil, subprocess, sys, time
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent)); from lab import NO, SID, as_platform, env_of, install, project, run, walk
sys.stdout.reconfigure(encoding="utf-8"); a = sys.argv[1:]; take = lambda n, d=None: a[a.index(n) + 1] if n in a else d  # noqa: E731
DW, WORK, PACK, TIMES = pathlib.Path(take("--dw")).resolve(), pathlib.Path(take("--work")).resolve(), pathlib.Path(take("--pack")).resolve(), int(take("--times", "24"))
base = WORK / f"killed {time.strftime('%H%M%S')}"; env = env_of(base / "home"); root, git = project(base, env); dw = root / "DIRECTOR/dw"; install("cld", PACK, root, env)
run(DW, "switch", "--project", root, cwd=root, env=env, want=(0,)); version = lambda: (dw / "current").read_text().splitlines()[0]  # noqa: E731
pack = base / "pack"; pack.mkdir(); [shutil.copytree(root / "DIRECTOR" / p, pack / p, ignore=shutil.ignore_patterns("__pycache__")) for p in ("tools", "adapters")]; shutil.copy2(DW, pack / DW.name)
if DW.stem != "dw": (pack / DW.name).rename(pack / ("dw" + DW.suffix))


def asked(line):
    raw = json.dumps({"session_id": SID[:-4] + f"{n:04d}", "cwd": str(root), "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": line}, "tool_use_id": "t"}).encode()
    rs = [run(*as_platform("cld", h), cwd=root, env=env, raw=raw) for e, h in walk(json.loads((root / ".claude/settings.local.json").read_text(encoding="utf-8"))) if e == "PreToolUse"]
    return any(r.returncode for r in rs), any(b"[NOT_CHECKED]" in r.stdout + r.stderr for r in rs)


def switch(wait=None):
    p = subprocess.Popen([str(pack / ("dw" + DW.suffix)), "switch", "--pack", str(pack), "--project", str(root)], cwd=root, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **NO); t = time.perf_counter()
    try: out = p.communicate(timeout=wait)[0]
    except subprocess.TimeoutExpired: p.kill(); p.communicate(); return None, ""
    return time.perf_counter() - t, f"exit {p.returncode}: " + out.decode("utf-8", "replace")


n = 0; (pack / "VERSION").write_text("9.0.0"); whole, said = switch(); bad = old = new = ended = late = 0
if "DW_SWITCH: OK" not in said: raise SystemExit(said)
print(f"one switch takes {whole * 1e3:.0f} ms")
for n in range(int(take("--first", "1")), TIMES + 1):
    was = version(); (pack / "VERSION").write_text(f"9.0.{n}"); done, said = switch(whole * n / TIMES); now = version(); killed = done is None; ended += not killed
    look = run(DW, "doctor", "--project", root, cwd=root, env=env).stdout.decode("utf-8"); fine = now in (was, f"9.0.{n}") and f"OK   {now} " in look
    stops, unsure = asked("git push --force origin main"); goes, unsure2 = asked("git status --short"); fine = fine and stops and not goes; late += unsure + unsure2
    again, said = switch(); fine = fine and "DW_SWITCH: OK" in said and version() == f"9.0.{n}"; old += now == was; new += now != was; bad += not fine
    print(f"{'ok  ' if fine else 'FAIL'} {whole * n / TIMES * 1e3:5.0f} ms {'killed' if killed else 'had ended'} | pointer: the {'new' if now != was else 'old'} one", "" if fine else f"stops {stops} goes {not goes} not checked {unsure} {unsure2}\n{look}\n{said}", flush=True)
print("KILLED:", "PASS" if not bad else f"FAIL {bad}", f"{TIMES - ended} kills, old {old}, new {new}; {late} of {2 * TIMES} actions after them met the limit of 3 s (the worst stopped, the rest went on)"); sys.exit(bool(bad))
