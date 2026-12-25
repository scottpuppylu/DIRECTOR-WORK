import collections, glob, json, sys
C, H, Two = collections.Counter(), collections.Counter(), collections.Counter()
for f in glob.glob(sys.argv[1] + "/*"):
    for line in open(f, encoding="utf-8"):
        s, who = json.loads(line)
        C[s] += 1
        H[who[0] if who else "?"] += 1
        tool = next((w for w in who if not w.startswith("selftest:") and not w.startswith("test_")), "own fixture")
        Two[(tool, s)] += 1
for name, c in (("COMMAND", C), ("CALLER", H), ("TOOL", Two)):
    for k, v in c.most_common(45):
        print(name, v, k)
