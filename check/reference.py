"""The same two files as the Rust program, from Python's own re. python -I -X utf8 -B check/reference.py DIR
Reads DIR/rs_answer.txt first: a question the step limit stopped is not asked here, Python has no limit."""
import json, re, sys, warnings
from re import _compiler as C, _parser as P
warnings.simplefilter("ignore"); d = sys.argv[1]
lines = lambda f: [json.loads(x) for x in open(f"{d}/{f}", encoding="utf-8")]
raw = lambda k, p: p if k == "s" else p.encode("latin-1")
esc = lambda s: "".join(c if 32 <= ord(c) < 127 else "<%x>" % (0xfffd if 0xd800 <= ord(c) < 0xe000 else ord(c)) for c in s)
with open(d + "/py_rules.txt", "w", newline="\n") as o:
    for f, k, p in lines("all.jsonl"):
        try:
            q = P.parse(raw(k, p), f); code = C._code(q, f); st = q.state
            names = "".join("".join("%x." % ord(c) for c in n) + f"={g}," for n, g in sorted(st.groupdict.items(), key=lambda x: x[1]))
            o.write(f"OK {int(f | st.flags)} {st.groups - 1} {names}| " + " ".join(str(int(w)) for w in code) + "\n")
        except Exception as e: o.write("ERR " + esc(str(e)) + "\n")
rules = [re.compile(raw(k, p), f) for f, k, p in lines("use.jsonl")]
span = lambda r, m: "-;" if m is None else "".join("%d,%d," % m.span(i) for i in range(r.groups + 1)) + ";"
with open(d + "/py_answer.txt", "w", newline="\n") as o:
    for (i, t), rs in zip(lines("cases.jsonl"), open(d + "/rs_answer.txt")):
        r = rules[i]; t = t if isinstance(r.pattern, str) else t.encode("latin-1"); was = rs.split(";")
        o.write("".join("STOPPED;" if was[n] == "STOPPED" else span(r, a(t)) for n, a in enumerate((r.search, r.match, r.fullmatch))) + "\n")
