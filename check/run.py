"""Everything, on this system. python -I -X utf8 -B check/run.py [OUT_DIR [SEED]]; exit 1 when a check fails."""
import hashlib, json, os, platform, re, statistics, subprocess, sys, tempfile, time
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); out = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else tempfile.mkdtemp(prefix="dwtry_")
exe = os.path.join(os.environ.get("CARGO_TARGET_DIR") or root + "/target", "release", "dwtry" + (".exe" if os.name == "nt" else ""))
PY = [sys.executable, "-I", "-X", "utf8", "-B"]; STEPS = "2000000"; rows, bad = [], []
def run(*c): r = subprocess.run(c, capture_output=True, text=True, encoding="utf-8"); print(r.stdout, r.stderr, flush=True); assert r.returncode == 0, (c, r.returncode); return r.stdout
def row(what, value, ok=None):
    rows.append((what, value, "" if ok is None else "ok" if ok else "FAILED"))
    if ok is False: bad.append(what)
assert sys.version_info[:3] == (3, 11, 9), "the reference is Python 3.11.9"
run(*PY, root + "/check/make.py", out, *sys.argv[2:3])
run(exe, "dump", out + "/all.jsonl", out + "/rs_rules.txt"); run(exe, "answer", out + "/use.jsonl", out + "/cases.jsonl", out + "/rs_answer.txt", STEPS)
run(*PY, root + "/check/reference.py", out)
read = lambda f: open(f"{out}/{f}", encoding="utf-8").read().splitlines()
a, b, src = read("py_rules.txt"), read("rs_rules.txt"), read("all.jsonl"); assert len(a) == len(b) == len(src)
diff = [i for i in range(len(a)) if a[i] != b[i]]
for i in diff[:10]: print("RULE", src[i][:200], "\n  python", a[i][:200], "\n  rust  ", b[i][:200])
row("rules compiled by both", f"{len(a)} ({sum(x.startswith('ERR') for x in a)} are broken on purpose)"); row("rules that came out different", len(diff), not diff)
a, b, cs = read("py_answer.txt"), read("rs_answer.txt"), read("cases.jsonl"); use = read("use.jsonl"); cut = json.load(open(out + "/split.json"))["own_cases"]; assert len(a) == len(b) == len(cs)
for name, lo, hi, limit in (("the project's rules", 0, cut, 0), ("made-up rules", cut, len(a), 200)):
    d = [i for i in range(lo, hi) if a[i] != b[i]]
    # Python 3.11 can give a group inside a possessive repeat ("{2,}+") a place where it did not match; same match, other group
    whole = lambda x: [s.split(",")[:2] for s in x.split(";")]
    odd = [i for i in d if re.search(r"[*+?}]\+", json.loads(use[json.loads(cs[i])[0]])[2]) and whole(a[i]) == whole(b[i])]; d = [i for i in d if i not in odd]
    row(f"same match, other group place inside a possessive repeat, {name}", len(odd)); st = sum(x.count("STOPPED") for x in b[lo:hi])
    for i in d[:8]: print("ANSWER", use[json.loads(cs[i])[0]][:160], cs[i][:160], "\n  python", a[i][:120], "\n  rust  ", b[i][:120])
    row(f"answers asked, {name}", 3 * (hi - lo)); row(f"answers that differ, {name}", len(d), not d); row(f"stopped by the limit, {name}", st, st <= limit)
# rules that explode
r = subprocess.run([exe, "slow", root + "/data/slow.jsonl", STEPS], capture_output=True, text=True, encoding="utf-8"); print(r.stdout, r.stderr)
ms = [float(x.split()[1]) for x in r.stdout.splitlines()]; row(f"exploding rules stopped (limit {STEPS} steps)", f"{len(ms)} rules, slowest {max(ms):.0f} ms", r.returncode == 0)
# 8 programs add to one file at the same time
for pad in (60, 6000):
    lost = joined = 0
    for k in range(3):
        f = f"{out}/append_{pad}_{k}.jsonl"; at = str(int(time.time() * 1000) + 500)
        ps = [subprocess.Popen([exe, "append", f, str(w), "200", str(pad), at]) for w in range(8)]; assert all(p.wait() == 0 for p in ps)
        good = set()
        for l in open(f, "rb").read().split(b"\n"):
            if not l: continue
            try: d = json.loads(l); assert len(d["p"]) == pad; good.add((d["w"], d["i"]))
            except Exception: joined += 1
        lost += 1600 - len(good)
    row(f"8 programs append, {pad}-byte lines, 3 x 1600 lines", f"lost {lost}, joined {joined}", not lost and not joined)
# start-up
run(exe, "pack", root + "/data/rules.jsonl", out + "/rules.bin"); call = json.dumps({"tool_name": "Bash", "tool_input": {"command": "ls -la src"}}).encode()
def median(c, n=30):
    v = []
    for _ in range(n + 1): t = time.perf_counter(); r = subprocess.run(c, input=call, capture_output=True); v.append((time.perf_counter() - t) * 1e3); assert r.returncode == 0, r
    return statistics.median(v[1:]), max(v[1:])
m, x = median([exe, "judge", out + "/rules.bin"]); row("one call: start, load the rules, run every rule once (30 runs)", f"median {m:.1f} ms, slowest {x:.1f} ms")
m, x = median([sys.executable, "-I", "-S", "-c", "pass"]); row("for comparison: an empty Python (30 runs)", f"median {m:.1f} ms, slowest {x:.1f} ms")
row("size of the program", f"{os.path.getsize(exe) / 1e6:.2f} MB"); row("size of the compiled rules", f"{os.path.getsize(out + '/rules.bin') / 1e6:.2f} MB")
row("sha256 of the compiled rules (must be the same on every system)", hashlib.sha256(open(out + "/rules.bin", "rb").read()).hexdigest()[:16])
text = f"### {platform.system()} {platform.machine()}, Python {platform.python_version()}\n\n| what | result | |\n|---|---|---|\n" + "".join("| %s | %s | %s |\n" % r for r in rows) + f"\n{'FAILED: ' + '; '.join(bad) if bad else 'ALL CHECKS PASSED'}\n"
print(text); open(out + "/summary.md", "w", encoding="utf-8").write(text)
if os.environ.get("GITHUB_STEP_SUMMARY"): open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8").write(text)
sys.exit(bool(bad))
