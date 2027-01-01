"""people.py PROGRAMS PACK NEXT WORK [PERSON ...]: three kinds of people on one platform, with the packs a release would have; the same on Windows, Mac and Linux.
new: an empty folder without git. eng: a repository with settings and hooks of its own. take: work half done, a second working folder, somebody's own pre-push check.
Each goes the whole way: install, health, a new version, back to the one before, remove. After it every file of his is as it was, byte for byte, with its rights, and his own
user folder holds nothing new. PROGRAMS: the folder with dw-care. The user folder is a throw-away one. Standard library only."""
import hashlib
import json
import os
import pathlib
import subprocess
import sys
import time

EXE = ".exe" if os.name == "nt" else ""
FILES = {"cld": ".claude/settings.local.json", "cdx": ".codex/hooks.json", "agy": ".agents/hooks.json"}
OURS = ("CLAUDE", "ANTHROPIC", "CODEX_", "OPENAI", "GEMINI", "ANTIGRAVITY", "DSH_", "DEEPSEEK", "DW_", "GIT_")


def write(path, text, mode=None):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode())
    if mode and os.name != "nt":
        path.chmod(mode)


def snap(root):
    """Everything in ROOT but what git itself writes when it is asked something, the list of what git must not see, and the record of what was checked: that one stays."""
    out = {}
    for p in sorted(root.rglob("*")):
        name = p.relative_to(root).as_posix()
        if p.is_file() and not name.startswith((".git/objects/", ".git/logs/", ".git/info/", ".git/worktrees/", ".git/director-audit/")) and name not in (".git/index", ".git/config"):
            out[name] = (hashlib.sha256(p.read_bytes()).hexdigest()[:12], oct(p.stat().st_mode & 0o777))
    return out


class Person:
    def __init__(self, who, work, platform):
        self.base = work / f"{platform} {who}"
        self.home, self.root = self.base / "home", self.base / ("我的 專案" if who == "new" else "project")
        self.home.mkdir(parents=True)
        self.root.mkdir()
        self.env = {k: v for k, v in os.environ.items() if not k.upper().startswith(OURS)}
        self.env |= {"HOME": str(self.home), "USERPROFILE": str(self.home), "CODEX_HOME": str(self.home / ".codex"), "GIT_CONFIG_NOSYSTEM": "1", "PYTHONUTF8": "1"}
        if who == "new":
            return
        self.git("init", "-q", "-b", "main")
        write(self.root / "app.py", "print('hi')\n")
        write(self.root / "CLAUDE.md", "# Rules\n- run the tests\n")
        hook = {"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "echo mine"}]}]}}
        for name in FILES.values():  # no line end, his own order, and nobody else may read it
            write(self.root / name, json.dumps(({"his": hook["hooks"]} if name.startswith(".agents") else {"z": 1, **hook})), 0o600)
        self.git("add", "app.py", "CLAUDE.md")
        self.git("-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "start")
        if who == "take":
            write(self.root / "app.py", "print('half done')\n")
            write(self.root / "TODO.md", "- half done\n")
            write(self.root / ".git/hooks/pre-push", "#!/bin/sh\nexit 0\n", 0o755)
            self.git("worktree", "add", "-q", "-b", "other", "../other")

    def git(self, *words):
        done = subprocess.run(["git", "-C", str(self.root), *words], env=self.env, capture_output=True, encoding="utf-8", errors="replace", stdin=subprocess.DEVNULL)
        if done.returncode:
            raise SystemExit(f"git {words}: {done.stderr}")
        return done.stdout


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    programs, pack, following, work = (pathlib.Path(a).resolve() for a in sys.argv[1:5])
    platform = json.loads((pack / "tools/EDITION.json").read_text("utf-8"))["platform"]
    versions = [(p / "PACK").read_text("utf-8").split("\t")[2] for p in (pack, following)]
    bad = 0
    for who in sys.argv[5:] or ["new", "eng", "take"]:
        person = Person(who, work, platform)
        root, trees = person.root, [person.root] + [person.base / "other"] * (who == "take")
        zero, home, config = [snap(t) for t in trees], snap(person.home), person.git("config", "--local", "--list") if who != "new" else ""

        def care(*words):
            begun = time.perf_counter()
            done = subprocess.run([str(programs / f"dw-care{EXE}"), *map(str, words), "--project", str(root)], cwd=root, env=person.env, capture_output=True, encoding="utf-8",
                                  errors="replace", stdin=subprocess.DEVNULL)
            return done.returncode, (done.stdout + done.stderr).strip(), time.perf_counter() - begun

        def step(what, fine, said, took=0.0):
            nonlocal bad
            bad += not fine
            last = said.splitlines()[-1] if said else ""
            print(f"{'ok  ' if fine else 'FAIL'} {platform} {who} {what} {took:.1f} s: {last[:150]}" + ("" if fine else f"\n----\n{said}\n----"), flush=True)

        def uses():
            return (root / "DIRECTOR/dw/current").read_text("utf-8").splitlines()[0].strip()

        # Codex and Antigravity have to be told by the user that they may: until then nobody may say that it is on
        waits = platform in ("cdx", "agy")

        def health(what):
            code, said, took = care("health")
            step(what, (code == 0) == ("真的有在擋" in said) and (code != 0 and ("信任" in said) if waits else code == 0), said, took)

        code, said, took = care("install", "--pack", pack)
        step("install", code == 0 and "DW_INSTALL: " + ("WAIT_FOR_YOU" if waits else "OK") in said and uses() == versions[0], said, took)
        if platform in FILES:
            step("every working folder has the hooks", all((t / FILES[platform]).is_file() and "guard." in (t / FILES[platform]).read_text("utf-8") for t in trees), str(len(trees)))
        health("health")
        code, said, took = care("install", "--pack", following)
        step("new version", code == 0 and uses() == versions[1], said, took)
        code, said, took = care("install", "--undo")
        step("back", code == 0 and uses() == versions[0], said, took)
        health("health after the way back")
        write(root / "DIRECTOR/REQUESTS.md", "his words\n")
        code, said, took = care("remove")
        step("remove", code == 0, said, took)
        kept = root / "DIRECTOR/REQUESTS.md"
        step("his words are still there", kept.is_file() and kept.read_text("utf-8") == "his words\n", "")
        for tree, was in zip(trees, zero):
            now = snap(tree)
            wrong = sorted(k for k in {*was, *now} if was.get(k) != now.get(k) and not k.startswith("DIRECTOR/") and not (who == "new" and k.startswith(".git/")))
            step(f"{tree.name}: every file of his is as it was", not wrong, ", ".join(f"{k} {was.get(k)} -> {now.get(k)}" for k in wrong))
            left = [k for k in now if k.startswith(("DIRECTOR/dw/", "DIRECTOR/tools/", "DIRECTOR/get/"))]
            step(f"{tree.name}: nothing of the program is left", not left, ", ".join(left[:8]))
        if who != "new":
            step("the settings of git are as they were", person.git("config", "--local", "--list") == config, "")
        new = sorted(k for k in set(snap(person.home)) - set(home) if not k.startswith((".codex/", "AppData/", ".cache/", "Library/")))  # what Codex, PowerShell and the systems keep
        step("his user folder", not new, ", ".join(new[:8]))
    print("PEOPLE:", "PASS" if not bad else f"FAIL {bad}")
    return int(bool(bad))


if __name__ == "__main__":
    sys.exit(main())
