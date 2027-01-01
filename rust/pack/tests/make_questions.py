"""Makes tests/data/versions.json: made-up releases and what ds_version.py and agy_version.py of 6.2.0 say to them. python -I -X utf8 rust/pack/tests/make_questions.py DS_VERSION.py AGY_VERSION.py
src/ready.rs puts the same to its own rule. "changed": an answer that is another one on purpose, and why."""
import json, pathlib, subprocess, sys, tempfile
HERE = pathlib.Path(__file__).resolve().parent
OLD = "the mark - of 3.x is no name for a new version in any edition"
GAP = "one number was left out: a release is missing, or the number is wrong"
# version, base, headings of CHANGELOG.md, tags; {m}: ds or agy
Q = [
    ("7.0.0+{m}.18", "7.0.0", ["7.0.0+{m}.18", "6.2.0+{m}.17"], ["v6.2.0+{m}.17"], None),
    ("7.0.0+{m}.1", "7.0.0", ["7.0.0+{m}.1", "6.2.0+{m}.17"], ["v6.2.0+{m}.17"], None),
    ("7.0.0+{m}.17", "7.0.0", ["7.0.0+{m}.17", "6.2.0+{m}.17"], ["v6.2.0+{m}.17"], None),
    ("7.0.0+{m}.18", "6.2.0", ["7.0.0+{m}.18", "6.2.0+{m}.17"], ["v6.2.0+{m}.17"], None),
    ("7.0.0+{m}.18", "7.0.0", ["6.2.0+{m}.17"], ["v6.2.0+{m}.17"], None),
    ("7.0.0+{m}.18", "7.0.0", ["7.0.0+{m}.18"], ["v6.2.0+{m}.19"], None),
    ("7.0.0+{m}.9", "7.0.0", ["7.0.0+{m}.9", "3.0.0-{m}.8"], ["v3.0.0-{m}.8"], None),
    ("7.0.0-{m}.18", "7.0.0", ["7.0.0-{m}.18", "6.2.0+{m}.17"], ["v6.2.0+{m}.17"], OLD),
    ("7.0.0+{m}.20", "7.0.0", ["7.0.0+{m}.20", "6.2.0+{m}.17"], ["v6.2.0+{m}.17"], GAP),
    ("7.0.0+{m}.0", "7.0.0", ["7.0.0+{m}.0"], [], None),
    ("7.0.0+{m}.018", "7.0.0", ["7.0.0+{m}.018", "6.2.0+{m}.17"], ["v6.2.0+{m}.17"], "a number with a 0 before it is read as another one by others"),
    ("7.0.0", "7.0.0", ["7.0.0"], [], None),
    ("7.0.0+other.18", "7.0.0", ["7.0.0+other.18", "6.2.0+{m}.17"], [], None),
    ("7.0+{m}.18", "7.0", ["7.0+{m}.18"], [], None),
]
out = []
for mark, tool, words in (("ds", sys.argv[1], ["check", "--repo"]), ("agy", sys.argv[2], ["--root"])):
    for version, base, heads, tags, why in Q:
        fill = lambda t: t.replace("{m}", mark)  # noqa: E731
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t:
            root = pathlib.Path(t); g = lambda *a: subprocess.run(["git", "-C", t, *a], capture_output=True, check=True)  # noqa: E731
            (root / "VERSION").write_text(fill(version) + "\n"); (root / "BASE_VERSION").write_text(base + "\n")
            (root / "CHANGELOG.md").write_text("# Changes\n\n" + "".join(f"## {fill(h)} (2027-01-07)\n\n- x\n\n" for h in heads), encoding="utf-8")
            g("init", "-q"); g("add", "-A"); g("-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "a")
            for tag in tags: g("tag", fill(tag))
            g("-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "--allow-empty", "-m", "b")
            done = subprocess.run([sys.executable, "-I", "-X", "utf8", tool, *words, t], capture_output=True, encoding="utf-8")
        row = {"edition": {"ds": "dsh"}.get(mark, mark), "version": fill(version), "base": base, "heads": [fill(h) for h in heads], "tags": [fill(x) for x in tags], "fine": done.returncode == 0}
        if why and row["fine"]: row["changed"] = why
        out.append(row); print(row["fine"], fill(version), (done.stdout + done.stderr).strip().splitlines()[-1][:120])
(HERE / "data").mkdir(exist_ok=True); (HERE / "data/versions.json").write_text(json.dumps(out, indent=1) + "\n", encoding="utf-8", newline="\n"); print("questions:", len(out))
