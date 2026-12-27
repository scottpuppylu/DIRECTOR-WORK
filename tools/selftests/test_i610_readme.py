"""6.1.0 KI-527: README.md and README.en.md are for people, START.md is what an AI reads, and one template makes the pages and pictures."""

I610_README_PARTS = ("README.md", "README.en.md", "START.md", "VERSION", "LICENSE", "NOTICE", "PURPOSE.md", "CHANGELOG.md", "docs/14_user_guide.md", "docs/15_upgrading.md", "director_work.example.json")


def i610_readme_copy(tmp, name, change=None, variant=False):
    """This repo's pages, their sources and what they link to, in a folder of their own; change(folder) spoils one thing."""
    root, folder = TOOLS.parent, tmp / f"i610_readme_{name}"
    for part in I610_README_PARTS:
        (folder / part).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(root / part, folder / part)
    for part in ("templates", "assets/readme", "docs"):
        shutil.copytree(root / part, folder / part, dirs_exist_ok=True)
    for part in {t.partition("#")[0] for t in re.findall(r"\]\((tools/[^)\s]+)\)", (root / "README.md").read_text(encoding="utf-8"))} | {
            "tools/REGRESSIONS.json", "tools/guard_rules.json", "tools/TOOL_WHEN.json", "tools/rules_registry.json"}:  # KI-537: what the page links to and counts from
        (folder / part).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(root / part, folder / part)
    (folder / "VERSION").write_text("6.1.0\n", encoding="utf-8")
    if (root / "README_REPO.json").is_file():
        shutil.copy2(root / "README_REPO.json", folder / "README_REPO.json")
        for guide in root.glob("adapters/*/README.md"):  # a platform's page sends the reader to its own guide
            (folder / guide.relative_to(root)).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(guide, folder / guide.relative_to(root))
    if variant:
        (folder / "BASE_VERSION").write_text("6.1.0\n", encoding="utf-8")
        (folder / "VARIANT_SYNC.md").write_text("# x\n\n## 所屬系列\n\n基板 `6.1.0`，`e93b51d`。\n\n" + "".join(
            f"## {part}\n\n無。\n\n" for part in ("新增", "沿用上游", "拿掉", "跨變體借用")) + "## 版號規則\n\n序號接續。\n", encoding="utf-8")
    if change:
        change(folder)
    return folder


def i610_swap(name, old, new, count=1):
    def change(folder):
        text = (folder / name).read_text(encoding="utf-8")
        assert old in text, f"{name} has no {old!r}"
        (folder / name).write_bytes(text.replace(old, new, count).encode("utf-8"))
    return change


I610_README_BAD = {  # name: (what is spoiled, a piece of the problem it has to print)
    "no start.md": (lambda d: (d / "START.md").unlink(), "MISSING START.md"),
    "no english page": (lambda d: (d / "README.en.md").unlink(), "MISSING README.en.md"),
    "a place gone": (i610_swap("README.md", '<a id="who"></a>', ""), 'MISSING README.md: the place <a id="who">'),
    "a place empty": (i610_swap("README.md", '<a id="credits"></a>', '<a id="credits"></a>\n\n<a id="extra"></a>'), "EMPTY README.md: nothing under credits"),
    "another block first": (i610_swap("README.md", "```text\n", "```text\nx\n```\n\n```text\n"), "BAD README.md: the first code block is not the start prompt"),
    "a prompt too long": (i610_swap("README.md", "\n2. ", "\n" + "x\n" * 9 + "2. "), "more than 12"),
    "a repo gone": (i610_swap("README.md", "| OpenAI Codex |", "OpenAI Codex |"), "under versions, cdx-DIRECTOR-WORKER has no row"),
    "a row without its release": (i610_swap("README.en.md", "agy-DIRECTOR-WORKER/releases/latest", "agy-DIRECTOR-WORKER/x", 9), "under versions, agy-DIRECTOR-WORKER has no row"),
    "no way to start.md": (i610_swap("README.md", "](START.md)", "](docs/14_user_guide.md)", 9), "BAD README.md: no link to START.md"),
    "a picture file gone": (lambda d: (d / "assets/readme/work-zh-narrow-dark.svg").unlink(), "assets/readme/work-zh-narrow-dark.svg is not there"),
    "a link to nothing": (i610_swap("README.md", "(docs/15_upgrading.md)", "(docs/99.md)"), "docs/99.md is not there"),
    "a jump to nothing": (i610_swap("README.md", "(#start)", "(#nowhere)"), "a link to #nowhere"),
    "a picture without words": (i610_swap("README.md", 'alt="兩種模式', 'alt="" title="兩種模式'), "a picture without alternative text"),
    "a picture in one language": (i610_swap("README.en.md", "<img ", "<br "), "not the same pictures as README.md"),
    "a heading in one language": (i610_swap("README.md", "### 2. 說過的，都記下來", "2. 說過的，都記下來"), "not the same ### headings"),
    "a picture too heavy": (lambda d: (d / "assets/readme/hero_a-zh-wide-dark.svg").write_text("<svg>" + "x" * 41000 + "</svg>", encoding="utf-8"), "over 40 KB"),
    "another way to pick": (i610_swap("START.md", "看不出來就用基板，不要停下來問", "看不出來就先問"), "BAD START.md: its first section"),
    "a page written by hand": (i610_swap("README.md", "這一次，你出現三次", "這一次，你出現過三次"), "BAD README.md: not what tools/readme_build.py makes"),
    "the prompt under a picture": (i610_swap("README.md", '<a id="start"></a>', '<img src="LICENSE" alt="x">\n\n<a id="start"></a>'), "BAD README.md: the start prompt is not before every picture"),
    "the prompt folded away": (i610_swap("README.md", '<a id="start"></a>', '<details>\n\n<a id="start"></a>'), "BAD README.md: the start prompt is not before every picture and every folded part"),
    "a word of the trade in front": (i610_swap("README.md", "一家小店要一頁菜單。", "一家小店要一頁菜單，先 commit 再推送。"), "it says commit, 推送"),
    "a word of the trade in a picture": (i610_swap("assets/readme/work-zh-wide-light.svg", ">菜單<", ">repo<"), "BAD assets/readme/work-zh-wide-light.svg: before the part for professionals it says repo"),
    "a promise the page dropped": (i610_swap("README.md", "說完 12 小時內有效", "說完有效"), "BAD claims.json: the page does not say"),
    "a promise with no test": (i610_swap("tools/REGRESSIONS.json", '"test_ki_003_registered_test_removed_fails"', '"test_x"', 9), "BAD claims.json: test_ki_003_registered_test_removed_fails is not a registered test"),
    "a part nobody answers for": (i610_swap("templates/readme/claims.json", '"p11":', '"p99":'), "BAD claims.json: p11 has no line"),
    "no template": (lambda d: (d / "templates/readme/page.md").unlink(), "BAD templates/readme"),
}


def i610_readme_wrong(module, tmp, label):
    """The spoiled copies this readme_check.py lets through, or says something else about."""
    wrong = []
    for name, (change, want) in I610_README_BAD.items():
        problems = module.check(i610_readme_copy(tmp, f"{label}_{name.replace(' ', '_')}", change))[1]
        if not any(want in problem for problem in problems):
            wrong.append(f"{name}: {problems[:3]}")
    return wrong


def test_610_readme_two_pages(tmp):
    """KI-527: what the old check held back is still held back in the new form, and what is new is checked: both languages have the same places,
    headings, pictures and code blocks; the prompt comes first; links and pictures are there; START.md picks a version in the same words
    in the five repos; the pages are what the template makes."""
    module = load_tool_240("readme_check")
    problems = module.check(i610_readme_copy(tmp, "good"))[1]
    check("readme 610: a whole copy passes", not problems, problems)
    wrong = i610_readme_wrong(module, tmp, "real")
    check("readme 610: every spoiled copy is found", not wrong, wrong)
    home = "docs/15_upgrading.md"
    for part in ("版號規則", "跨變體借用"):
        bad = i610_readme_copy(tmp, f"home_{part}", i610_swap(home, f"## {part}", "## x"))
        check(f"readme 610: the base keeps {part} in docs/15", f"MISSING {home}: {part} (write 無 when there is nothing to say)" in module.check(bad, kind="base")[1])
    good = i610_readme_copy(tmp, "variant", variant=True)
    check("readme 610: a variant keeps its own sections in VARIANT_SYNC.md", module.check(good) == ("variant", []), module.check(good))
    sync = (good / "VARIANT_SYNC.md").read_text(encoding="utf-8")
    for old, new, want in (("## 拿掉\n", "## x\n", "MISSING VARIANT_SYNC.md: 拿掉"), ("## 新增\n\n無。", "## 新增\n", "EMPTY VARIANT_SYNC.md: 新增"),
                           ("`6.1.0`", "6.1.0", "the base version `6.1.0`"), ("`e93b51d`", "", "no frozen base commit"),
                           ("## 跨變體借用\n\n無。", "## 跨變體借用\n\n有一些。", "跨變體借用 is the table")):
        (good / "VARIANT_SYNC.md").write_text(sync.replace(old, new), encoding="utf-8")
        check(f"readme 610: a variant: {want}", any(want in p for p in module.check(good)[1]), module.check(good))
    old = tmp / "i610_readme_old"
    old.mkdir()
    (old / "README.md").write_text(README_VARIANT_300, encoding="utf-8")
    (old / "BASE_VERSION").write_text("3.0.0\n", encoding="utf-8")
    check("readme 610: a repo that still follows an older base is checked as before", module.check(old) == ("variant", []), module.check(old))
    (old / "BASE_VERSION").write_text("6.1.0\n", encoding="utf-8")
    check("readme 610: from 6.1.0 on the new form is asked", "MISSING START.md" in module.check(old)[1], module.check(old))

    repo = i610_readme_copy(tmp, "rev")
    for args in (("init", "-q"), ("config", "user.email", "selftest@example.invalid"), ("config", "user.name", "selftest"),
                 ("config", "core.autocrlf", "false"), ("add", "-A"), ("commit", "-q", "-m", "x")):
        subprocess.run(["git", "-C", str(repo), *args], capture_output=True)
    I610_README_BAD["a page written by hand"][0](repo)
    check("readme 610: --rev reads the commit, the folder is read without it", not module.check(repo, "HEAD")[1] and module.check(repo)[1], module.check(repo, "HEAD"))

    source = TOOLS / "readme_check.py"
    for name, swaps, spared in (("i610_rm_places", [("        if place not in under:\n", "        if False:\n")], "a place gone"),
                                ("i610_rm_same", [("            if here != there:\n", "            if False:\n")], "a heading in one language"),
                                ("i610_rm_choose", [("    if choose is None or ", "    if False and ")], "another way to pick"),
                                ("i610_rm_made", [("    if made is not None:\n", "    if False:\n")], "a page written by hand"),
                                ("i610_rm_rows", [("            if not row or not (", "            if False and not (")], "a repo gone")):
        spoiled = mutant(source, swaps, name)
        if spoiled is not None:
            change, want = I610_README_BAD[spared]
            try:
                found = spoiled.check(i610_readme_copy(tmp, name, change))[1]
            except (AttributeError, KeyError):
                found = []
            killed(f"readme 610: without the check for {spared}", not any(want in p for p in found))


def test_610_readme_is_made(tmp):
    """KI-527: readme_build.py compares by default, writes with --write, and orders the picture sources so that a phone gets the narrow one, and
    a desktop keeps the wide one also when the GitHub account has a fixed theme (its script switches on every source it reads as dark)."""
    folder = i610_readme_copy(tmp, "made")
    expect("readme build: the files in the repo are what the template gives", "readme_build.py", 0, "--repo", folder, says="README_BUILD: PASS")
    told = [alt for alt in re.findall(r'<img [^>]*alt="([^"]*)" width', (folder / "README.md").read_text(encoding="utf-8")) if len(alt) < 15]
    check("readme build: a picture's whole description stands on the page", not told, told)
    i610_swap("templates/readme/text.json", "貼一段話，就開始", "換過的字", 9)(folder)
    expect("readme build: a changed text shows as STALE and nothing is written", "readme_build.py", 1, "--repo", folder,
           says=["STALE README.md", "STALE assets/readme/end-zh-wide-dark.svg", "README_BUILD: FAIL"])
    expect("readme build: --write writes them", "readme_build.py", 0, "--repo", folder, "--write", says="written=")
    expect("readme build: and then they are the same", "readme_build.py", 0, "--repo", folder, says="stale=0")
    (folder / "templates/readme/text.json").write_text("{", encoding="utf-8")
    expect("readme build: a source nobody can read is INVALID, never a pass", "readme_build.py", 2, "--repo", folder, says="README_BUILD: INVALID")

    build = load_tool_240("readme_build")
    media = [re.search(r'media="([^"]*)"', line).group(1) for line in build.picture("x", "zh", "甲").splitlines() if "<source" in line]
    githubs_dark = [m for m in media if "(prefers-color-scheme: dark)" in m]  # what its script finds, by these very letters
    check("readme build: narrow sources come first", [("max-width" in m) for m in media] == [True, True, False], media)
    check("readme build: the only source GitHub's script switches on is the wide dark one", githubs_dark == [media[2]] and "max-width" not in media[2], media)
    svg = build.draw('<svg viewBox="0 0 9 9"><text class="ink" x="4" y="9" font-size="10">{{k}}</text></svg>', {"k": ["甲\n乙", "a & b"]}, "zh", "dark")
    check("readme build: a line break is a new line of the same column", '甲<tspan x="4" dy="15.0">乙</tspan>' in svg, svg[-200:])
    check("readme build: text is escaped", "a &amp; b" in build.draw('<svg><text x="4" y="9" font-size="10">{{k}}</text></svg>', {"k": ["甲", "a & b"]}, "en", "light"))


def test_610_a_platform_changes_words_only(tmp):
    """KI-527: a platform's README_REPO.json changes values of the page and words in a picture, never the template; a word that is not
    there is an error; base_sync_check takes the pages that are made this way without an entry, and still stops one that was edited."""
    folder = i610_readme_copy(tmp, "platform")
    (folder / "README_REPO.json").write_text(json.dumps({"title": "Tool-X", "words": {"end": {"h": ["甲平台開始", "Start on X"]}}}), encoding="utf-8")
    expect("readme platform: its own words make other files", "readme_build.py", 0, "--repo", folder, "--write", says=["WROTE README.md", "WROTE assets/readme/end-zh-wide-dark.svg"])
    page, drawn = (folder / "README.md").read_text(encoding="utf-8"), (folder / "assets/readme/end-zh-wide-dark.svg").read_text(encoding="utf-8")
    check("readme platform: the title and the word are there, the rest of the picture stays", page.startswith("# Tool-X\n") and "甲平台開始" in drawn and "MIT 授權" in drawn, drawn[-300:])
    sync = load_tool_240("base_sync_check")
    files = {p.relative_to(folder).as_posix(): p.read_bytes().replace(b"\r\n", b"\n") for p in folder.rglob("*") if p.is_file()}
    made = sync.made_pages(files)
    check("readme platform: base_sync_check knows what is made", {"README.md", "README.en.md", "assets/readme/end-zh-wide-dark.svg"} <= made, sorted(made)[:5])
    files["README.md"] += b"x\n"
    check("readme platform: a page edited by hand is not", "README.md" not in sync.made_pages(files) and "README.en.md" in sync.made_pages(files))
    check("readme platform: without README_REPO.json nothing is taken as made", not sync.made_pages({k: v for k, v in files.items() if k != "README_REPO.json"}))
    spoiled = mutant(TOOLS / "base_sync_check.py", [("if files.get(path) == text.encode(\"utf-8\")}", "}")], "i610_made_any")
    if spoiled is not None:
        killed("readme platform: taken as made without looking at the bytes", "README.md" in spoiled.made_pages(files))
    (folder / "README_REPO.json").write_text(json.dumps({"words": {"end": {"hh": ["x", "x"]}}}), encoding="utf-8")
    expect("readme platform: a word that is not in the picture is an error", "readme_build.py", 2, "--repo", folder, says="README_BUILD: INVALID ValueError")


def test_610_start_is_read_first(tmp):
    """KI-527: the chain an AI reads begins with START.md; a repo from before 6.1.0, and a project that has an older pack, still begins with README.md."""
    module = load_tool_240("memory_size_check")
    d = tmp / "i610_start"
    (d / "docs").mkdir(parents=True)
    row = "| `docs/a.md` | x | **每輪必讀** |\n"
    for name, text in (("README.md", row), ("BOOTSTRAP.md", "b\n"), ("docs/a.md", "a\n")):
        (d / name).write_text(text, encoding="utf-8")

    def names():
        return [p.relative_to(d).as_posix() for p in module.must_read_files(d)]
    check("start 610: no START.md: the README as before", names() == ["README.md", "BOOTSTRAP.md", "docs/a.md"], names())
    (d / "START.md").write_text(row, encoding="utf-8")
    (d / "README.md").write_text("for people\n", encoding="utf-8")
    check("start 610: START.md is read, the README is not", names() == ["START.md", "BOOTSTRAP.md", "docs/a.md"], names())
    (d / "START.md").write_text("no map\n", encoding="utf-8")
    check("start 610: a START.md without the map is no pass", "START.md has no must-read map" in module.no_map(d), module.no_map(d))
    text = (TOOLS.parent / "START.md").read_text(encoding="utf-8")
    for repo in load_tool_240("readme_check").SERIES:
        check(f"start 610: START.md can send the AI to {repo}", re.search(r"^\|.*github\.com/[\w.-]+/" + re.escape(repo) + r" ", text, re.M) is not None)
    spoiled = mutant(TOOLS / "memory_size_check.py", [('"START.md" if (root / "START.md").is_file() else "README.md"', '"README.md"')], "i610_start_first")
    if spoiled is not None:
        (d / "START.md").write_text(row, encoding="utf-8")
        killed("start 610: START.md passed over", spoiled.must_read_files(d)[0].name != "START.md")


def test_610_readme_quiz(tmp):
    """KI-537: every command the page shows as `stops` or `runs` is given to the real guard, in a project like the one the page describes."""
    root = tmp / "i610_quiz" / "shop"
    for name, text in (("DIRECTOR/BRIEF.md", "x"), ("photos/a.jpg", "x"), ("notes.md", "x"), ("app.py", "1"), ("b.py", "1")):
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text + "\n", encoding="utf-8")
    for args in (("init", "-q", "-b", "main"), ("config", "user.email", "selftest@example.invalid"), ("config", "user.name", "selftest"),
                 ("add", "app.py", "b.py", "notes.md", "photos"), ("commit", "-q", "-m", "x")):
        subprocess.run(["git", "-C", str(root), *args], capture_output=True)
    for name, text in ((".env", "K=1"), ("album/1.jpg", "x"), ("app.py", "2"), ("b.py", "2"), ("empty/.keep", "")):
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text + "\n", encoding="utf-8")
    env = {k: v for k, v in os.environ.items() if not k.startswith(("CLAUDE", "DW_"))}

    def stops(tool, command):
        call = {"session_id": "s1", "cwd": str(root), "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": {"command": command}}
        proc = subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "hook_guard.py"), "--rules", str(TOOLS / "guard_rules.json")],
                              input=json.dumps(call), capture_output=True, encoding="utf-8", cwd=root, env=env)
        return {0: "reminds" if proc.stdout.strip() else "runs", 2: "stops"}.get(proc.returncode, f"exit {proc.returncode}")
    quiz = json.loads((TOOLS.parent / "templates/readme/quiz.json").read_text(encoding="utf-8"))
    wrong = {i["show"]: found for i in quiz["items"] if (found := stops("Bash", i["show"])) != ("stops" if i["stops"] else "runs")}
    check("readme 610: the answers of the quiz are what the guard does", not wrong, wrong)
    wrong = {f["show"]: found for f in quiz["forms"] if (found := stops(f["tool"], f["show"])) != "stops"}
    check("readme 610: every other form the page lists is stopped", not wrong, wrong)
    shown = {i["show"] for i in quiz["items"]}
    check("readme 610: the quiz has both answers, and the command to try by hand is one of them",
          {i["stops"] for i in quiz["items"]} == {True, False} and {"git push origin main", "npm test"} <= shown)
    page = (TOOLS.parent / "README.md").read_text(encoding="utf-8")
    check("readme 610: the text the page prints is what the guard says", all(piece in (TOOLS / "hook_guard.py").read_text(encoding="utf-8") + page and piece in page
          for piece in ("這一步還沒執行", "不要換別的寫法做同一件事")))


import statistics


def test_610_readme_counts(tmp):
    """KI-537: the numbers of the page are counted from the repo's files; a rule more changes the page, and an old page is red."""
    build, folder = load_tool_240("readme_build"), i610_readme_copy(tmp, "counts")
    rules = json.loads((folder / "tools/guard_rules.json").read_text(encoding="utf-8"))
    rules["rules"].append(dict(rules["rules"][0], id="G99"))
    (folder / "tools/guard_rules.json").write_text(json.dumps(rules, ensure_ascii=False), encoding="utf-8")
    made = build.of_folder(folder)[1]["README.md"]
    check("readme 610: a rule more is counted", f"規則表有 {len(rules['rules'])} 條" in made, made[:80])
    expect("readme 610: and the page that says the old number is stale", "readme_build.py", 1, "--repo", folder, says="STALE README.md")
    here = TOOLS.parent / "templates/readme"
    raw, told = json.loads((here / "check_times.json").read_text(encoding="utf-8")), json.loads((here / "measured.json").read_text(encoding="utf-8"))["values"]
    for name, key in (("git status", "status"), ("npm test", "npm"), ("git push", "push")):
        runs = sorted(raw[name])
        found = [statistics.median(runs), runs[int(len(runs) * 0.9)], runs[-1]]
        check(f"readme 610: {name}: the page's milliseconds are those of the runs", all(abs(told[f"{key}_{k}"] - v) <= 3 for k, v in zip(("p50", "p90", "max"), found)), (found, told))
    size = load_tool_240("memory_size_check")
    read = sum(len(p.read_bytes().replace(b"\r\n", b"\n")) for p in size.must_read_files(TOOLS.parent))
    said = int(told["read_bytes"].replace(",", ""))
    check("readme 610: what is read at the start is what the page says (within 5%)", abs(read - said) <= said * 0.05, (read, said))
    check("readme 610: and about 4% of 200,000 tokens", 0.035 <= int(told["read_tokens"].replace(",", "")) / 200000 <= 0.045, told["read_tokens"])


def test_610_readme_moments(tmp):
    """KI-537: the picture of one round names the moments setup_project_settings.py wires, and only the two that can stop say so."""
    words = json.loads((TOOLS.parent / "templates/readme/text.json").read_text(encoding="utf-8"))["moments"]
    drawn = {w for w in words.values() if isinstance(w, str) and re.fullmatch(r"[A-Z][A-Za-z]+", w)}
    source = (TOOLS / "setup_project_settings.py").read_text(encoding="utf-8")
    wired = {name for name in ("SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PreCompact", "Stop", "SubagentStop", "SessionEnd", "Notification")
             if f'"{name}"' in source}
    check("readme 610: the picture and the setup have the same moments", drawn == wired, (sorted(drawn), sorted(wired)))
    figure = (TOOLS.parent / "templates/readme/figures/moments-wide.svg").read_text(encoding="utf-8")
    stop = next(k for k, v in words.items() if v == "會停")
    check("readme 610: two of them stop", figure.count("{{" + stop + "}}") == 2, figure.count("{{" + stop + "}}"))


I610_README_MENTIONS = {  # file: how many lines name README.md / README.en.md, and why that is no order to an AI to read the page
    "START.md": (3, "one says it need not be read, one is the map with `不用讀`, one is for a repo without START.md"),
    "templates/readme/choose.md": (1, "the same line for a repo without START.md"),
    "docs/14_user_guide.md": (3, "for people: where the prompt and the takeover sentence are"),
    "templates/VARIANT_README.md": (1, "for who maintains a variant"), "templates/VARIANT_SYNC.md": (1, "for who maintains a variant")}


def test_610_no_ai_is_sent_to_the_readme(tmp):
    """KI-537: the page may be long because no AI reads it. A line that names it anywhere an AI reads is listed here with its reason; a new one is red."""
    root, found = TOOLS.parent, {}
    for path in [root / "START.md", root / "BOOTSTRAP.md", root / "PURPOSE.md", *(root / "docs").glob("*.md"), *(root / "templates").rglob("*.md")]:
        name = path.relative_to(root).as_posix()
        if name.startswith("templates/readme/page"):
            continue
        n = sum(bool(re.search(r"(?<![\w/])README(?:\.en)?\.md", line)) for line in path.read_text(encoding="utf-8").splitlines())
        if n:
            found[name] = n
    check("readme 610: every line that names the README is known", found == {k: v[0] for k, v in I610_README_MENTIONS.items()}, found)
    asks = re.compile(r"(?:請|先|要|改)讀 ?`?README(?:\.en)?\.md|[Rr]ead (?:the )?README(?:\.en)?\.md")
    said = [p.name for p in TOOLS.glob("*.py") if asks.search(p.read_text(encoding="utf-8")) and p.name != "memory_size_check.py"]
    check("readme 610: no tool tells an AI to read it", not said, said)
