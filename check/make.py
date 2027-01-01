"""Questions for one run. python -I -X utf8 -B check/make.py OUT_DIR [SEED [HOW_MANY_MADE_UP_RULES]]
Reads data/rules.jsonl (the project's own public rules). Writes
  all.jsonl    every rule to compile: the project's, the standard library's, made-up ones, broken ones
  use.jsonl    the rules to ask questions of: the project's, then the made-up ones that compile
  cases.jsonl  [rule number, text]: strings made from the rule itself, then changed a little
The same seed gives the same questions on every system (the standard library part follows the installed Python)."""
import ast, glob, json, os, random, re, sys, warnings
from re import _constants as K, _parser as P
warnings.simplefilter("ignore")
out, seed, N = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 24, int(sys.argv[3]) if len(sys.argv) > 3 else 20000
here = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); R = random.Random(seed)
os.makedirs(out, exist_ok=True)
lines = lambda f: [json.loads(x) for x in open(f, encoding="utf-8")]
own = [(f, k, p) for f, k, p in lines(here + "/data/rules.jsonl")]
# ---- the standard library's rules
FN = {"compile", "search", "match", "fullmatch", "sub", "subn", "split", "findall", "finditer"}
lib = {}
for path in sorted(glob.glob(os.path.dirname(os.__file__) + "/**/*.py", recursive=True)):
    if "site-packages" in path: continue
    try: tree = ast.parse(open(path, encoding="utf-8", errors="replace").read())
    except (SyntaxError, ValueError): continue
    for n in ast.walk(tree):
        if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and n.func.attr in FN and isinstance(n.func.value, ast.Name) and n.func.value.id == "re" and n.args:
            try: p = ast.literal_eval(n.args[0])
            except (ValueError, TypeError): continue
            if isinstance(p, str): lib[0, "s", p] = 1
            elif isinstance(p, bytes): lib[0, "b", p.decode("latin-1")] = 1
# ---- made up
CH = list("abzAZ09_ -/.,:;'\"=<>#&!~`@%{}") + list("\n\t\r\x00\x1c\x7f\x85\xa0\xb2\xb5\xdf\xe9\xff\u0130\u0131\u017f\u0345\u03b9\u03c2\u03c3\u1e9e\u1fbe\u212a\u212b\u2028\ufb05\ufb06\u6a94\u0663\u2167\uffff") + list("\U00010400\U00010428\U0001f600\U0001e921\U0010ffff")
ESC = ["\\d", "\\D", "\\w", "\\W", "\\s", "\\S"]
def lit():
    c = R.choice(CH) if R.random() < .5 else R.choice("abcdefgrstiIkKsS")
    return "\\" + c if c in ".^$*+?{}[]\\|()#- \t\n" and R.random() < .9 else c
def cls():
    s = "[" + ("^" if R.random() < .25 else "")
    for _ in range(R.randint(1, 5)):
        q = R.random()
        if q < .3:
            a = R.choice([0x41, 0x61, 0x30, 0x100, 0x370, 0x4e00, 0xfff0, 0x10000, 0x10400]); s += "\\U%08x-\\U%08x" % (a, a + R.choice([0, 1, 5, 25, 90, 300, 3000]))
        elif q < .5: s += R.choice(ESC)
        elif q < .6: s += R.choice(["\\b", "\\n", "\\x41", "\\u017f", "\\101", "\\-", "\\]"])
        else: c = R.choice(CH + list("kKsSiI")); s += "\\" + c if c in "]\\^-[" else c
    return s + "]"
def pat(d, st):
    q = R.random()
    if d <= 0 or q < .30: return lit()
    if q < .36: return "".join(lit() for _ in range(R.randint(2, 7)))
    if q < .48: return cls()
    if q < .54: return R.choice(ESC)
    if q < .60: return R.choice([".", "^", "$", "\\b", "\\B", "\\A", "\\Z"])
    if q < .72: return "".join(pat(d - 1, st) for _ in range(R.randint(1, 4)))
    if q < .80: return "(?:" + "|".join(pat(d - 1, st) if R.random() < .93 else "" for _ in range(R.randint(2, 5))) + ")"
    if q < .86:
        n = len(st) + 1; st.append(None); h = "("
        if R.random() < .3: st[n - 1] = f"g{n}"; h = f"(?P<g{n}>"
        b = pat(d - 1, st); st[n - 1] = st[n - 1] or ""
        return h + b + ")"
    if q < .89 and st:
        n = R.randrange(len(st))
        return f"(?P={st[n]})" if st[n] else R.choice([f"\\{n + 1}", f"(?({n + 1}){lit()}|{lit()})"])
    if q < .94: return R.choice(["(?=", "(?!", "(?<=", "(?<!", "(?>", "(?i:", "(?-i:", "(?s-i:", "(?a:", "(?m:"]) + pat(d - 1, st) + ")"
    a = pat(d - 1, st)
    return (f"(?:{a})" if len(a) > 1 else a) + R.choice(["*", "+", "?", "{2}", "{1,3}", "{,4}", "{2,}", "{0}"]) + R.choice(["", "", "?", "+"])
FL = [0, 0, 0, 2, 2, 2, 8, 16, 10, 18, 64, 66, 256, 258]
made = {}
while len(made) < N * .5: made[R.choice(FL), "s", "".join(pat(3, st) for st in [[]] for _ in range(R.randint(1, 5)))] = 1
BAD = list("()[]{}*+?|\\^$-,<>=!:#P1290") + ["(?", "(?P<", "(?P=", "(?<=", "(?<!", "(?(", "\\", "\\x", "\\u12", "{2,1}", "{99999999999}", "**", "[z-a]", "(?i)", "[", "(?P<1a>", "(?P<a>", "\\99", "\\8", "\\q", "(?-", "(?i-", "(?>", "++", "{,", "\u0130", "\n"]
base = own + sorted(lib); broken = {}
while len(broken) < N * .5:
    f, k, s = R.choice(base)
    for _ in range(R.randint(1, 3)):
        i = R.randint(0, len(s)); q = R.random()
        s = s[:i] + R.choice(BAD) + s[i:] if q < .55 else s[:i] + s[i + R.randint(1, 3):] if q < .8 else s[:i] + R.choice(BAD) + s[i + 1:]
    if k == "b" and not all(ord(c) < 256 for c in s) or "\\N{" in s: continue  # \N{name} is left out of the program on purpose
    broken[f, k, s] = 1
every = list(dict.fromkeys(own + [x for x in sorted(lib) if "\\N{" not in x[2]] + list(made) + list(broken)))
dump = lambda f, v: open(f"{out}/{f}", "w", encoding="utf-8", newline="\n").writelines(json.dumps(x, ensure_ascii=True) + "\n" for x in v)
dump("all.jsonl", every)
# ---- texts
TRAPS = ["\n", "\u212a", "\u017f", "\u0131", "\u0130", "\u0663", "\x1c", "\x85", "\u2028", "\u0301", "\u200d", "\u00b2", "\u2167", "\u6a94", "\U0001f600", "\r\n", " ", "\t", "'", '"', "\\", "$", "-", "_", "A", "z", "0", "\x00", "\u00df", "\u1e9e", "\u03c2", "\u00b5"]
def text(t, fl):
    s = ""
    for op, av in t:
        if op is K.LITERAL: c = chr(av); s += R.choice([c, c.swapcase()[:1]]) if fl & re.I else c
        elif op is K.NOT_LITERAL: s += R.choice("aZ0 _\u6a94")
        elif op is K.ANY: s += R.choice("aZ0 _/\u6a94")
        elif op is K.IN:
            o, v = R.choice(av)
            s += R.choice("aZ0 /.-\u6a94\u00b2") if o is K.NEGATE or av[0][0] is K.NEGATE or o is K.CATEGORY else chr(v) if o is K.LITERAL else chr(R.randint(v[0], min(v[1], v[0] + 90)))
        elif op is K.BRANCH: s += text(R.choice(av[1]), fl)
        elif op is K.SUBPATTERN: s += text(av[3], (fl | av[1]) & ~av[2])
        elif op in (K.MAX_REPEAT, K.MIN_REPEAT, K.POSSESSIVE_REPEAT):
            for _ in range(R.randint(av[0], min(av[1] if av[1] is not K.MAXREPEAT else av[0] + 3, av[0] + 3))):
                if len(s) < 300: s += text(av[2], fl)
        elif op is K.ATOMIC_GROUP: s += text(av, fl)
    return s
use, cases = [], []
for src, rounds in ((own, 8), (list(made)[:4000], 3)):
    for f, k, p in src:
        try: q = p if k == "s" else p.encode("latin-1"); re.compile(q, f); t = P.parse(q, f)
        except Exception: continue
        i = len(use); use.append((f, k, p)); texts = {"": 1}
        for _ in range(rounds):
            g = text(t, t.state.flags)[:400]; q = R.randint(0, len(g)); texts[g] = 1
            texts[g[:q] + R.choice(TRAPS) + g[q:]] = 1; texts[R.choice("a \n/") + g + R.choice(TRAPS)] = 1
            if g: q = R.randrange(len(g)); texts[g[:q] + g[q + 1:]] = 1; texts[g[:q] + R.choice(TRAPS) + g[q + 1:]] = 1
        cases += [(i, s) for s in texts if not any(0xd800 <= ord(c) < 0xe000 for c in s) and (k == "s" or all(ord(c) < 256 for c in s))]
    if src is own: first = (len(use), len(cases))
dump("use.jsonl", use); dump("cases.jsonl", cases)
json.dump({"own_rules": first[0], "own_cases": first[1]}, open(out + "/split.json", "w"))
print("rules to compile", len(every), "(own", len(own), "library", len(lib), "made up", len(made), "broken", len(broken), ") | questions of own rules", first[1], "of made-up rules", len(cases) - first[1])
