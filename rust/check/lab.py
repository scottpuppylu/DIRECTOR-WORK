"""What parity.py and broken.py share: a throw-away project with DW 6.2.0 in it, and the hooks started as each platform starts them."""
import json, os, pathlib, re, subprocess, sys
NT = os.name == "nt"; PY = [sys.executable, "-I", "-X", "utf8"]; SID = "11111111-2222-4333-8444-555555555555"
BASH = next((p for p in (os.path.join(os.environ.get("ProgramFiles", ""), r"Git\bin\bash.exe"),) if os.path.exists(p)), "bash"); SH = BASH.replace(r"\bin\bash", r"\usr\bin\sh") if NT else "sh"
NO = {"creationflags": 0x08000000} if NT else {}


def env_of(home):
    bad = ("CLAUDE", "ANTHROPIC", "CODEX", "OPENAI", "GEMINI", "GOOGLE_", "DEEPSEEK", "DSH_", "DW_", "ANTIGRAVITY", "GIT_")
    (home / "tmp").mkdir(parents=True, exist_ok=True)
    return {**{k: v for k, v in os.environ.items() if not k.upper().startswith(bad)}, "HOME": str(home), "USERPROFILE": str(home), "TEMP": str(home / "tmp"), "TMP": str(home / "tmp"), "GIT_CONFIG_GLOBAL": os.devnull}


def run(*argv, cwd, env, raw=b"", want=None):
    done = subprocess.run([str(x) for x in argv], cwd=cwd, env=env, input=raw, capture_output=True, timeout=300, **NO)
    if want is not None and done.returncode not in want: raise SystemExit(f"{argv}\n{done.stdout.decode('utf-8', 'replace')[-1500:]}\n{done.stderr.decode('utf-8', 'replace')[-1500:]}")
    return done


def install(platform, pack, root, env):
    d, go = root / "DIRECTOR", lambda *x, want=(0,): run(*PY, *x, cwd=root, env=env, want=want)
    if platform == "cdx": go(pack / "adapters/codex/cdxdw.py", "--repo", root, "install", "--mode", "general", "--hooks", "on", "--execute")
    elif platform == "agy": go(pack / "adapters/antigravity/agy_setup.py", "--repo", root, "--init-director", "--runtime-guard", "--apply")
    else:
        d.mkdir(); (d / "director_work.json").write_text(json.dumps({"schema_version": 1, "mode": "general"}), encoding="utf-8"); (d / "DIRECTOR_LOG.md").write_text("# log\n", encoding="utf-8")
        (d / "RESUME_STATE.md").write_text("PROGRESS: 1\nDOING: x\nNEXT_STEP: y\n", encoding="utf-8")
        go(pack / "tools/install.py", "install", "--rules", pack, "--to", d / "tools", "--execute")
        if platform == "dsh": go(pack / "adapters/deepseek/install_deepseek.py", "install", "--to", d, "--execute"); go(d / "adapters/deepseek/dsh_push_check.py", "install", "--repo", root)
        else: go(pack / "adapters/claude/hooks.py", "apply", "--repo", root, "--tools", d / "tools", "--", "--runtime-guard", "--danger-guard", "--stop-gate", "--resume-inject", d / "RESUME_STATE.md", want=(0, 1))


def project(base, env):
    """A small git project, and the function that runs git in it."""
    root = base / "p"; root.mkdir(parents=True); git = lambda *x: run("git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", *x, cwd=root, env=env, want=(0,)).stdout.decode().strip()  # noqa: E731
    git("init", "-q", "-b", "main"); (root / "a.py").write_text("x=1\n"); (root / "src").mkdir(); (root / "src/b.py").write_text("y=1\n"); (root / ".gitignore").write_text("DIRECTOR/\n.claude/\n.codex/\n.agents/\n.env\n")
    git("add", "."); git("commit", "-qm", "a"); git("remote", "add", "origin", "https://example.invalid/x.git"); (root / ".env").write_text("A=1\n")
    return root, git


def as_platform(platform, hook):
    """The argv the platform makes of one hook of its settings."""
    if hook.get("args") is not None: return [hook["command"], *hook["args"]]
    if platform == "cdx": return ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", hook.get("commandWindows") or hook["command"]] if NT else ["sh", "-c", hook["command"]]
    if platform == "agy" and NT: return f'cmd.exe /d /s /c "{hook["command"]}"'
    return [BASH, "-c", hook["command"]]


def walk(v, event=""):
    if isinstance(v, dict) and isinstance(v.get("command"), str): yield event, v
    elif isinstance(v, dict):
        for k, x in v.items(): yield from walk(x, k if k[:1].isupper() else event)
    elif isinstance(v, list):
        for x in v: yield from ((e, {**h, "_matcher": v_m}) for v_m in [x.get("matcher") if isinstance(x, dict) else None] for e, h in walk(x, event))


def fits(matcher, call):
    tool = call.get("tool_name") or (call.get("toolCall") or {}).get("name") or call.get("source") or ""
    return not matcher or matcher == "*" or re.search(f"^(?:{matcher})$", tool) is not None
