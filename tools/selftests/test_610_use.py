"""6.1.0 KI-529: what DW and the project already have is put before the model at the moment it is of use. What counts is what the host hands to the
model (hookSpecificOutput.additionalContext, or the plain words of a session's start), not what a hook prints."""


def u610_hook(tool, args, call, cwd):
    """(exit, the text the model gets, all of stdout) of one hook program as the host starts it."""
    done = subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / tool), *map(str, args)], input=json.dumps(call), capture_output=True, encoding="utf-8",
                          errors="replace", cwd=cwd, timeout=120, env={k: v for k, v in os.environ.items() if k != "CLAUDE_CODE_SESSION_ID"})
    out = done.stdout.strip()
    if call.get("hook_event_name") == "SessionStart":
        return done.returncode, out, out + done.stderr
    try:
        return done.returncode, str((json.loads(out).get("hookSpecificOutput") or {}).get("additionalContext") or "") if out else "", out + done.stderr
    except (ValueError, AttributeError):
        return done.returncode, "", out + done.stderr  # plain words after a tool call: the user's screen, never the model


def u610_project(tmp, name, files=None, config=None):
    """A project with a DIRECTOR folder and one commit."""
    root = tmp / name
    (root / "DIRECTOR").mkdir(parents=True)
    (root / "DIRECTOR" / "director_work.json").write_text(json.dumps({"language": {"user": "zh-TW"}, **(config or {})}), encoding="utf-8")
    for rel, text in {"src/app.py": "x = 1\n", **(files or {})}.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    for words in (("init", "-q"), ("add", "-A"), ("commit", "-q", "-m", "start")):
        git225(root, *words)
    return root


def u610_after(root, tool, tool_input, **more):
    """What the model gets after this tool call, with the base's own hooks alone."""
    call = {"hook_event_name": "PostToolUse", "session_id": "s-1", "cwd": str(root), "tool_name": tool, "tool_input": tool_input, "tool_response": {"stdout": ""}, **more}
    return u610_hook("audit_log.py", ["append", "--log", root / ".git" / "audit.jsonl"], call, root)


def test_610_530_after_a_call_the_model_gets_the_reminder(tmp):
    """KI-530: a time later than now is written into a log. With the base alone the reminder was plain text, which a host shows to nobody but the user."""
    root = u610_project(tmp, "u530")
    line = "2031-05-01 10:00 PASS\n"
    code, told, out = u610_after(root, "Write", {"file_path": str(root / "DIRECTOR" / "DIRECTOR_LOG.md"), "content": line})
    check("530: the model gets H-179", code == 0 and "HINT H-179" in told, (code, out))
    code, told, out = u610_after(root, "Read", {"file_path": str(root / "src" / "app.py")})
    check("530: nothing to say is still no output at all", code == 0 and out == "", out)


def u610_have(root, asked, tools=None):
    done = subprocess.run([sys.executable, "-I", "-X", "utf8", str((tools or TOOLS) / "dw.py"), "have", asked, "--repo", str(root)], capture_output=True, encoding="utf-8",
                          errors="replace", cwd=root, timeout=120)
    return done.returncode, done.stdout + done.stderr


def test_610_532_one_question_finds_what_dw_itself_has(tmp):
    """KI-532, the case of 2026-12-27: the user said "you must keep thinking of better ways, first fix the rule"; the clause was in docs/01 all along, and
    a search of the project could not see DW's own files."""
    root = u610_project(tmp, "u532", {
        "DIRECTOR/PLAN.md": "# 計劃\n\n- 每天收工前把草地的顏色和參考照片對一次，不像就記下來\n",
        "DIRECTOR/DECISION_REGISTER.md": "# 決定\n\n| 編號 | 日期 | 決定 |\n| --- | --- | --- |\n| PO-01 | 2026-12-01 | 草地顏色以參考照片為準 |\n| PO-02 | 2026-12-02 | 停做：塑膠草地 |\n",
        "DIRECTOR/DW-5.1.0/tools/_runtime.py": "# old\n", "DIRECTOR/DW-5.1.0/tools/gate_check.py": "# old\n", "DIRECTOR/DW-5.1.0/tools/grass_old_tool.py": "# old\n",
        "DIRECTOR/DW-5.1.0/PURPOSE.md": "# 舊版\n\n草地顏色舊版規則\n", "DIRECTOR/DW-5.1.0/docs/01_old.md": "# 舊版\n\n草地顏色舊版規則\n",
        "src/grass_color.py": "x = 1\n"})
    code, out = u610_have(root, "你要一直發想，先把制度定下來")
    check("532: the clause that was there", code == 0 and "docs/01_roles_authority.md:12 " in out and "先想有沒有更好的做法" in out, (code, out[:900]))
    code, out = u610_have(root, "發想更好的做法")
    check("532: the name of a subject lists it, the key sentence first", code == 0 and out.splitlines()[1].startswith("- docs/01_roles_authority.md:12 "), out[:600])
    code, out = u610_have(root, "草地 顏色 grass_color")
    check("532: the project's rule, what the user said, the file", all(w in out for w in ("PLAN.md:3", "PO-01", "src/grass_color.py")), out[:1500])
    check("532: an older DW left in the project is not in use", "DW-5.1.0" not in out and "舊版" not in out, out[:1500])
    check("532: says what was and was not looked at", "CHECKED DW_HAVE: " in out and "NOT_CHECKED DW_HAVE: " in out and "條 DW " in out, out[-600:])
    code, out = u610_have(root, "塑膠草地 換一種")
    check("532: what the user stopped", "使用者叫停過的" in out, out[:900])
    loose = tmp / "loose" / "DIRECTOR"
    loose.mkdir(parents=True)
    for name in ("PLAN.md", "_bak_PLAN.md"):
        (loose / name).write_text("# 計劃\n\n- 草地顏色每天和照片對一次再收工\n", encoding="utf-8")
    (loose / "DIRECTOR_LOG.md").write_text("", encoding="utf-8")
    code, out = u610_have(loose.parent, "草地 顏色")
    check("532: a project folder that is no checkout; a copy put aside is not in use", "- PLAN.md:3" in out and "- _bak_PLAN.md" not in out, out[:900])
    lone = tmp / "lone"
    lone.mkdir()
    for path in [p for p in TOOLS.glob("*.*") if p.is_file() and p.name != "RULES_TEXT.jsonl"]:
        (lone / path.name).write_bytes(path.read_bytes())
    code, out = u610_have(root, "草地 顏色", lone)
    check("532: DW's text not beside the tools is said", code == 0 and "RULES_TEXT.jsonl" in out.partition("NOT_CHECKED DW_HAVE")[2], out[-500:])


def test_610_532_a_limit_reached_is_said(tmp):
    """KI-532: a walk stops at its limit; the answer said nothing of the rest."""
    have = load_tool_240("have_it")
    root = tmp / "plain"
    (root / "a").mkdir(parents=True)
    for n in range(6):
        (root / "a" / f"f{n}.txt").write_text("x", encoding="utf-8")
    have.scope.WALK_LIMIT, walk = 4, have.scope.walk
    have.scope.walk = lambda folder, limit=4: walk(folder, 4)
    result = have.look(["zebra"], None, root)
    check("532: the limit is in what was not looked at", any("第 4 個以後的檔案" in line for line in result["scope"]), result["scope"])
    check("532: and that DW itself was not", any("DW 自己的規則" in line for line in result["scope"]), result["scope"])


def test_610_529_every_part_has_a_subject(tmp):
    """KI-529: a new tool, template, chapter or rule nobody can look up under a subject turns red, and so does a text file older than the documents."""
    reg = load_tool_240("rules_registry")
    repo = TOOLS.parent
    check("529: this version is complete", reg.topic_problems(repo) == [], reg.topic_problems(repo)[:5])
    copy = tmp / "copy"
    for rel in ("docs", "templates", "tools"):
        shutil.copytree(repo / rel, copy / rel, ignore=shutil.ignore_patterns("__pycache__", "selftests", ".dw_state"))
    for rel in ("PURPOSE.md", "BOOTSTRAP.md"):
        shutil.copyfile(repo / rel, copy / rel)
    (copy / "templates" / "NEW_CARD.md").write_text("# 新的卡\n", encoding="utf-8")
    with open(copy / "docs" / "03_communication.md", "a", encoding="utf-8") as fh:
        fh.write("\n## 全新的一節\n\n- 這是一條剛加進來、還沒有主題的規則\n")
    table = json.loads((copy / "tools" / "TOOL_WHEN.json").read_text(encoding="utf-8-sig"))
    table["tools"]["brand_new"] = {"when": "on_demand"}
    (copy / "tools" / "TOOL_WHEN.json").write_text(json.dumps(table), encoding="utf-8")
    rules = json.loads((copy / "tools" / "RULES_REGISTRY.json").read_text(encoding="utf-8-sig"))
    rules["rules"].append({"id": "NEW-1", "source": "docs/99_gone.md#nowhere", "sentence": "全新的規則一句"})
    (copy / "tools" / "RULES_REGISTRY.json").write_text(json.dumps(rules), encoding="utf-8")
    found = reg.topic_problems(copy)
    for name in ("templates/NEW_CARD.md", "docs/03_communication.md#全新的一節", "tools/brand_new.py", "NEW-1"):
        check(f"529: {name} without a subject is named", any(p.startswith(f"TOPIC_MISSING {name} ") for p in found), found)
    check("529: and the text file is old", any(p.startswith("RULES_TEXT_OLD") and "--write" in p for p in found), found)
    (copy / "docs" / "09_memory.md").unlink()
    check("529: a subject that names what is gone", any(p.startswith("TOPIC_GONE") and "09_memory" in p for p in reg.topic_problems(copy)), None)


U610_HAVE = "總監發想制度：每件事都要先發想再動手，沒有發想紀錄不准派工"  # the words of that day


def u610_tokens(text):
    """No fewer than a model counts, by its characters: 1.4 for one of Chinese, a third for another."""
    wide = sum("\u3000" <= c <= "\uffef" for c in text)
    return round(wide * 1.4 + (len(text) - wide) / 3)


def u610_start(root, source="startup", session="s-1"):
    """What the model gets at the start (or after a compaction) with the base's own hooks."""
    call = {"hook_event_name": "SessionStart", "source": source, "session_id": session, "cwd": str(root), "transcript_path": str(root / "talk" / f"{session}.jsonl")}
    if source in ("startup", "clear"):
        return u610_hook("handoff.py", ["takeover", "--hook", "--director", root / "DIRECTOR"], call, root)
    return u610_hook("resume_inject.py", ["--file", root / "DIRECTOR" / "RESUME_STATE.md"], call, root)


def u610_wire(root, *events):
    """The settings a base installation writes, of the EVENTS named."""
    rows = {"start": ("SessionStart", "startup|clear", "handoff.py\" takeover --hook"), "compact": ("SessionStart", "resume|compact", "resume_inject.py\" --file x"),
            "add": ("PostToolUse", "*", "audit_log.py\" append --log x"), "narrow": ("PostToolUse", "Edit", "audit_log.py\" append --log x")}
    hooks = {}
    for name in events:
        event, matcher, tail = rows[name]
        hooks.setdefault(event, []).append({"matcher": matcher, "hooks": [{"type": "command", "command": f"python \"{TOOLS.as_posix()}/{tail}"}]})
    path = root / ".claude" / "settings.local.json"
    path.parent.mkdir(exist_ok=True)
    path.write_text(json.dumps({"hooks": hooks}), encoding="utf-8")


def test_610_529_the_opening_says_what_there_is(tmp):
    """KI-529, KI-542: at the start and after a compaction one short line says how to ask; which moments are not wired is said only when one is not."""
    root = u610_project(tmp, "u529s", {"DIRECTOR/RESUME_STATE.md": "PROGRESS: 1\nDOING: a\nNEXT_STEP: b\nCOMMS: none\n"})
    u610_wire(root, "start", "compact", "add")
    code, told, _ = u610_start(root)
    lines = told.splitlines()
    text = next((line for line in lines if 'dw.py" have "' in line), "")
    check("529: the start says how to ask, and no word that all is well", code == 0 and "要新做或新加" in text and " 已接 " not in told, told[-900:])
    check("529: short", len(text.replace(TOOLS.as_posix(), "DIRECTOR/tools")) <= 120, len(text))
    check("529: once a conversation", "要新做或新加" not in u610_start(root, "resume")[1], None)
    check("529: again after each compaction", all(u610_start(root, "compact")[1].count("要新做或新加") == 1 for _ in range(2)), None)
    u610_wire(root, "start", "compact", "narrow")
    told = u610_start(root, session="s-2")[1]
    check("529: a hook that sees only one tool does not serve the moment", "已接 2/5 " in told and "沒接上：新增時（" in told and "不會有人提醒" in told, told[-900:])
    u610_wire(root, "start")
    told = u610_start(root, session="s-3")[1]
    check("529: what is missing and what is missed by it", "已接 1/5 " in told and "壓縮後（" in told and "setup_project_settings.py" in told, told[-900:])
    lines = load_tool_240("tool_use").lines(root / "DIRECTOR", settings=[])
    check("529: doctor and setup say it where nothing is wired", any("已接 0/5 " in line for line in lines), lines)


def test_610_529_a_passage_a_program_wrote(tmp):
    """The case of 2026-12-27: python added a section to PLAN.md, a row to the decisions and one to the memory; nobody asked whether it was there already
    (it was, in docs/01). No writing tool was used, so nothing that looks at Write or Edit saw it."""
    root = u610_project(tmp, "u529a", {
        "DIRECTOR/PLAN.md": "# 計劃\n\n- 每天收工前把草地的顏色和參考照片對一次，不像就記下來\n",
        "DIRECTOR/DECISION_REGISTER.md": "# 決定\n\n| 編號 | 決定 |\n| --- | --- |\n| PO-01 | 草地顏色以參考照片為準 |\n",
        ".gitignore": "talk/\n.dw_state/\n"})
    u610_start(root)
    code, told, _ = u610_after(root, "Bash", {"command": "git status"}, transcript_path=str(root / "talk" / "s-1.jsonl"))
    check("529: nothing new, nothing said", code == 0 and "H-529" not in told, told)

    def add(rel, text):
        with open(root / rel, "a", encoding="utf-8") as fh:
            fh.write(text)
        return u610_after(root, "Bash", {"command": "python tmp_edit.py"}, transcript_path=str(root / "talk" / "s-1.jsonl"))[1]
    told = add("DIRECTOR/PLAN.md", f"\n## 發想\n\n- {U610_HAVE}\n")
    check("529: the plan: the passage, what is like it, the question", "HINT H-529" in told and "總監發想制度" in told and "docs/01_roles_authority.md:12「" in told and "已有相近的" in told, told)
    check("529: and the subject it belongs to", "發想更好的做法" in told, told)
    told_all = [told]
    told = u610_after(root, "Bash", {"command": "ls"}, transcript_path=str(root / "talk" / "s-1.jsonl"))[1]
    check("529: once", "H-529" not in told, told)
    told = add("DIRECTOR/DECISION_REGISTER.md", "| PO-02 | 每天收工前把草地的顏色和參考照片對一次，不像就要記下來再改 |\n")
    check("529: the decision: the project's own rule is the nearest", "HINT H-529" in told and "PLAN.md:3" in told, told)
    told_all.append(told)
    (root / "talk" / "memory").mkdir(parents=True)  # the first note of a project: the folder was not there when the conversation began
    (root / "talk" / "memory" / "ideas-first.md").write_text("做任何事之前先想三個更好的做法，再挑一個去做，不要直接動手\n", encoding="utf-8")
    told = add("talk/memory/MEMORY.md", "- [先發想](ideas-first.md)：動手前先想有沒有更好的做法，使用者十二月說的\n")
    told_all.append(told)
    check("529: a new memory file and its line in one question", told.count("H-529") == 1 and "ideas-first.md" in told and "MEMORY.md" in told, told)
    for text in told_all:
        check("529: short", u610_tokens(next(line for line in text.splitlines() if "H-529" in line)) <= 220, text)
    for name in ("DIRECTOR/DECISION_REGISTER.md", "talk/memory/again.md"):
        with open(root / name, "a", encoding="utf-8") as fh:
            fh.write(f"| PO-09 | 2026-12-27 | {U610_HAVE} |\n")
        told = u610_after(root, "Bash", {"command": "python again.py"}, transcript_path=str(root / "talk" / "s-1.jsonl"))[1]
        check("529: the same passage in another file is not asked about again", "H-529" not in told, told)


def test_610_529_nothing_alike_is_not_shown_as_alike(tmp):
    """The case of 2026-12-27: "a list of the tools nobody uses" had been there for weeks as tool_use.py, in other words; three lines that had nothing to do
    with it were shown as most like it. Nothing alike: that is said, and the nearest subjects are named for the model to choose from."""
    dw = [line for line in u610_have(u610_project(tmp, "u529i", {}), "點子清單")[1].splitlines() if "IDEAS.md" in line]
    check("529: a file kept with others in one template is found", dw and "templates/DIRECTOR_FILES.md:" in dw[0], dw)
    root = u610_project(tmp, "u529o", {"DIRECTOR/PLAN.md": "# 計劃\n"})
    asked = "新做一支程式，把專案裡沒有人在用的工具列成清單"
    code, out = u610_have(root, asked)
    lines = out.splitlines()
    check("529: no line that is not like it", code == 0 and "字面上沒有很像的，不代表沒有" in lines[0] and not any(line.startswith("DW 自己的") for line in lines), out[:900])
    check("529: the subject and its tool", any(line.startswith("- 做好沒人用：") and "tools/tool_use.py" in line for line in lines[:4]), out[:900])
    check("529: another wording is asked for", "換兩三種說法再查" in out and "NONE_ALIKE" in out, out[:900])
    u610_start(root)
    with open(root / "DIRECTOR" / "PLAN.md", "a", encoding="utf-8") as fh:
        fh.write(f"\n- {asked}\n")
    told = u610_after(root, "Bash", {"command": "python x.py"})[1]
    check("529: the reminder too", "HINT H-529" in told and "做好沒人用" in told and "不代表沒有" in told and "docs/" not in told, told)


def test_610_529_what_is_not_asked(tmp):
    """KI-529: a ticked box, a state file, what git brought, a text put back, another project's file, and no more than four a round."""
    root = u610_project(tmp, "u529n", {"DIRECTOR/PLAN.md": "# 計劃\n\n- [ ] 第一件要做的事情在這裡\n", ".gitignore": ".dw_state/\n"})
    u610_start(root)
    plan = root / "DIRECTOR" / "PLAN.md"

    def ask(command="python x.py"):
        return u610_after(root, "Bash", {"command": command})[1]
    plan.write_text(plan.read_text(encoding="utf-8").replace("[ ]", "[x]").replace("這裡", "這裡（12-27 完成）"), encoding="utf-8")
    check("529: a ticked box", "H-529" not in ask(), None)
    (root / "DIRECTOR" / "RESUME_STATE.md").write_text("PROGRESS: 做到第三步，接下來要把所有的檔案整理好再交出去給下一個人\n", encoding="utf-8")
    check("529: a state file", "H-529" not in ask(), None)
    git225(root, "add", "-A")
    git225(root, "commit", "-q", "-m", "tick")
    git225(root, "checkout", "-q", "-b", "side")
    whole = plan.read_text(encoding="utf-8")
    plan.write_text(whole + "- 分支上早就寫好的一條規則，不是這一次新加的東西\n", encoding="utf-8")
    git225(root, "commit", "-q", "-am", "side")
    git225(root, "commit", "-q", "--amend", "--no-edit", "--date", "2026-01-01T00:00:00")
    git225(root, "checkout", "-q", "-")
    ask()
    git225(root, "merge", "-q", "--ff-only", "side")
    check("529: what git brought", "H-529" not in ask("git merge side"), None)
    whole = plan.read_text(encoding="utf-8")
    text = "- 每次交件前先把畫面從頭到尾看一次，看完才寫報告\n"
    plan.write_text(whole + text, encoding="utf-8")
    check("529: a new one", "H-529" in ask(), None)
    plan.write_text(whole, encoding="utf-8")
    ask()
    plan.write_text(whole + text, encoding="utf-8")
    check("529: put back: not asked twice", "H-529" not in ask(), None)
    said = []
    for text in ("外野手接到球之後先看二壘有沒有人再決定傳哪裡", "燈光開到最亮的時候草皮不可以反白或看不到割痕", "售票口的隊伍超過二十人就多開一個窗口賣票",
                 "錄影檔案每個星期五搬到外接硬碟再清空記憶卡", "雨停以後先用推水器把內野的積水推掉才能開打", "便當訂單最晚前一天下午四點以前送到廚房"):
        plan.write_text(plan.read_text(encoding="utf-8") + f"- {text}\n", encoding="utf-8")
        said.append(ask())
    check("529: four a round, the last one says so", ["H-529" in t for t in said] == [True, True, True, False, False, False] and "這一輪不再問" in said[2], said)
    (root / "DIRECTOR" / "director_work.json").write_text(json.dumps({"runtime": {"hints": {"off": ["H-529"], "practice_files": ["docs/HOW.md"]}}}), encoding="utf-8")
    plan.write_text(plan.read_text(encoding="utf-8") + "- 這個專案說了不要提醒，所以加再長的一段也不會出聲\n", encoding="utf-8")
    check("529: a project that turned it off", "H-529" not in ask(), None)


def u610_before(root, tool, tool_input, session="s-1"):
    """What the hook answers before the call: "" or the reason it is held back."""
    payload = {"hook_event_name": "PreToolUse", "session_id": session, "cwd": str(root), "tool_name": tool, "tool_input": tool_input,
               "transcript_path": str(root / "talk" / f"{session}.jsonl")}
    done = subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "rule_hints.py"), "before"], input=json.dumps(payload).encode("utf-8"),
                          capture_output=True, cwd=root)
    out = done.stdout.decode("utf-8").strip()
    check("540: the hook ends well", done.returncode == 0, done.stderr.decode("utf-8", "replace")[-600:])
    answer = json.loads(out)["hookSpecificOutput"] if out else {}
    check("540: a stop is a deny with its reason", not answer or answer["permissionDecision"] == "deny", out)
    return answer.get("permissionDecisionReason", "")


def test_610_540_asked_before_it_is_written(tmp):
    """The trial of 2026-12-27 with a real model: asked after the writing, it changed one line and kept its own new set of rules. Asked before, with the
    thing itself in front of it, nothing is written yet. Once: the next writing passes whatever it says, and nothing is asked again afterwards."""
    root = u610_project(tmp, "u540", {"DIRECTOR/PLAN.md": "# 計劃\n\n1. 第二關的地圖\n", "AGENTS.md": "# 規則\n\n- 用繁體中文\n", "tools/build.py": '"""把遊戲打包成壓縮檔。"""\n'})
    u610_start(root)
    write = f"python - <<'EOF'\nimport pathlib\np = pathlib.Path('DIRECTOR/PLAN.md')\np.write_text(p.read_text(encoding='utf-8') + '''\n- {U610_HAVE}\n''', encoding='utf-8')\nEOF"
    told = u610_before(root, "Bash", {"command": write})
    check("540: held back, with the words of what is there", "還沒寫" in told and "docs/01_roles_authority.md:" in told and "動手前先想有沒有更" in told, told)
    check("540: three ways on", told.index("有更好的做法就直接寫") < told.index("用現成的") < told.index("改原來那條") < told.index("其實不一樣") and "標成被取代" in told and "再寫一次就放行" in told, told)
    check("540: short", u610_tokens(told) <= 220, (u610_tokens(told), told))
    check("540: the second time it passes", u610_before(root, "Bash", {"command": write}) == "", "")
    with open(root / "DIRECTOR" / "PLAN.md", "a", encoding="utf-8") as fh:
        fh.write(f"\n- {U610_HAVE}\n")
    after = u610_after(root, "Bash", {"command": write})[1]
    check("540: not asked again after the writing", "H-529" not in after, after)
    kept = subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "dw.py"), "have", "--repo", str(root), "--chose", "不一樣：這是本專案的派工門檻"], capture_output=True)
    out = subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "dw.py"), "have", "--repo", str(root), "--chosen"], capture_output=True).stdout.decode("utf-8")
    check("540: what came of it is kept", kept.returncode == 0 and "停過 1 次：照寫 1 次" in out and "本專案的派工門檻" in out, out)
    # the same matter in another file, in another conversation
    check("540: the same matter once", u610_before(root, "Write", {"file_path": str(root / "DIRECTOR" / "THINK.md"), "content": f"# 制度\n\n{U610_HAVE}\n"}, "s-2") == "", "")


def test_610_540_a_tool_that_is_there(tmp):
    root = u610_project(tmp, "u540t", {"AGENTS.md": "# 規則\n", "tools/build.py": '"""把遊戲打包成壓縮檔，檔名帶版本編號，放進 out 資料夾。"""\n'})
    told = u610_before(root, "Write", {"file_path": "tools/find_unwired.py", "content": '"""找出蓋好的保護機制哪些沒接上、沒有人用。"""\nimport os\n'})
    check("540: DW's own tool is named with what it does", "還沒寫" in told and "tools/" in told and "doctor.py" in told, told)
    check("540: and passes", u610_before(root, "Write", {"file_path": "tools/find_unwired.py", "content": '"""找出蓋好的保護機制哪些沒接上、沒有人用。"""\n'}) == "", "")
    told = u610_before(root, "Bash", {"command": "cat > tools/pack_game.py <<'EOF'\n# 把遊戲打包成壓縮檔，檔名帶版本編號\nimport zipfile\nEOF"}, "s-3")
    check("540: the project's own tool too", "tools/build.py" in told, told)


def test_610_540_what_is_not_held_back(tmp):
    root = u610_project(tmp, "u540n", {"DIRECTOR/PLAN.md": f"# 計劃\n\n1. 第二關的地圖\n2. {U610_HAVE}\n", "AGENTS.md": "# 規則\n\n- 用繁體中文\n",
                                       "DIRECTOR/DECISION_REGISTER.md": "# 決定\n", "DIRECTOR/RESUME_STATE.md": "PROGRESS: x\n", "tools/build.py": "x = 1\n"})
    calls = {
        "a rule of the project's own": ("Bash", {"command": "echo '- 所有美術檔名用小寫加底線，每次改地圖要一起改小地圖' >> AGENTS.md"}),
        "code of the product": ("Write", {"file_path": "src/think.py", "content": f'"""{U610_HAVE}"""\n'}),
        "a page of the product": ("Write", {"file_path": "docs/story.md", "content": f"{U610_HAVE}\n"}),
        "how things stand": ("Bash", {"command": f"echo '- {U610_HAVE}' >> DIRECTOR/RESUME_STATE.md"}),
        "what the user decided": ("Bash", {"command": f"echo '| PO-02 | {U610_HAVE} |' >> DIRECTOR/DECISION_REGISTER.md"}),
        "the line that is changed": ("Edit", {"file_path": "DIRECTOR/PLAN.md", "old_string": f"2. {U610_HAVE}", "new_string": f"2. {U610_HAVE}，小修正除外"}),
        "one that points to what is there": ("Bash", {"command": f"echo '- {U610_HAVE}（照 PLAN.md、docs/01_roles_authority.md 和 PURPOSE.md）' >> AGENTS.md"}),
        "a tool that is changed": ("Edit", {"file_path": "tools/build.py", "old_string": "x = 1", "new_string": "# 找出蓋好的保護機制哪些沒接上、沒有人用\nx = 1"}),
        "a new tool of the product": ("Write", {"file_path": "tools/map_convert.py", "content": '"""把地圖檔轉成遊戲用的格式，檢查每一格都走得到。"""\n'}),
        "looking for it": ("Bash", {"command": f"grep -rn '{U610_HAVE}' DIRECTOR/PLAN.md AGENTS.md"}),
        "the list from DW's own form": ("Write", {"file_path": "DIRECTOR/IDEAS.md", "content": "# IDEAS（還沒變成工單的點子；採用時開工單，在狀態欄寫工單編號）\n"}),
    }
    for n, (what, (tool, given)) in enumerate(calls.items()):
        told = u610_before(root, tool, given, f"n-{n}")
        check(f"540: {what} is not held back", told == "", told)


def u610_talk(root, session, *said):
    """A conversation the user opened."""
    path = root / "talk" / f"{session}.jsonl"
    path.parent.mkdir(exist_ok=True)
    path.write_text("".join(json.dumps({"type": "user", "timestamp": "2026-12-27T01:00:00Z", "message": {"role": "user", "content": text}}, ensure_ascii=False) + "\n" for text in said), encoding="utf-8")


U610_ASK = "把第二關的地圖做出來，入口放在左下角，出口放在右上角，中間要有三條路可以走，做完把截圖放到 out 資料夾，回報哪些地方還沒做完，用繁體中文寫。"


def test_610_540_before_work_is_handed_over(tmp):
    """KI-531, L-067: held back for a fact only: the order is not there, the same work went out before. Nobody looked, nobody checked: said, never a stop."""
    root = u610_project(tmp, "u540d", {"DIRECTOR/PLAN.md": "# 計劃\n", "DIRECTOR/DIRECTOR_LOG.md": "# 紀錄\n\nDISPATCH WO-3 rev=1\n",
                                       "DIRECTOR/orders/WO-7_map.md": "# WO-7 地圖第二關\n\nWORK_ORDER_ID: WO-7\n", "DIRECTOR/orders/WO-3_old.md": "# WO-3 舊的\n"})
    u610_talk(root, "s-1", "開始吧")
    hand = {"description": "做地圖", "prompt": f"做 WO-7。{U610_ASK}", "subagent_type": "general-purpose"}
    check("540: an order nobody checked goes out", u610_before(root, "Agent", hand) == "", "")
    event = lambda given: u610_hook("rule_hints.py", ["event", "PreToolUse", "--repo", root], {"hook_event_name": "PreToolUse", "session_id": "s-9", "cwd": str(root), "tool_name": "Agent", "tool_input": given}, root)[2]  # noqa: E731
    told = event(hand)
    check("540: and is told so (KI-531)", "H-405" in told and "WO-7 還沒做派工前檢查" in told, told)
    told = u610_before(root, "Agent", {**hand, "description": "again"}, "s-2")
    check("540: the same work a second time, with when it went out", "交辦過一樣的事" in told and "WO-7" in told and u610_tokens(told) <= 220, told)
    check("540: the same call passes", u610_before(root, "Agent", {**hand, "description": "again"}, "s-2") == "", "")
    told = u610_before(root, "Agent", {"prompt": "做 WO-55，照工單做，做完回報。"}, "s-6")
    check("540: an order that is not there", "WO-55 沒有工單檔" in told, told)
    check("540: and passes", u610_before(root, "Agent", {"prompt": "做 WO-55，照工單做，做完回報。"}, "s-6") == "", "")
    for what, given in (("one that went out before", {"prompt": "接著 WO-3 上次停的地方，先看它的交接，再把沒做完的兩項做完。" + "做完在同一個檔案補一行結果。" * 4}),
                        ("one that only reads", {"prompt": "找出哪些檔案用到舊的字型名稱，列出檔名和行號，不要改任何東西。" * 3, "subagent_type": "Explore"}),
                        ("work with no order", {"prompt": "幫主角做一副新的手套，皮革材質，五指分開，放進資產資料夾，再接到角色的手上，截兩張近照。做完列出改了哪些檔。"}),
                        ("research", {"prompt": "研究三個開源的輸入法怎麼處理聯想，各試一次，整理成比較表，最後提三個我們沒想過的做法。" * 2})):
        told = u610_before(root, "Agent", given, "s-4")
        check(f"540: {what} goes out", told == "", told)


def test_610_540_more_than_was_asked_holds_nothing_back(tmp):
    """The user, 2026-12-27: held back only for what is wrong; doing more is not held back."""
    root = u610_project(tmp, "u540m", {"DIRECTOR/PLAN.md": "# 計劃\n", "DIRECTOR/orders/WO-1.md": "# WO-1 選單\n\nWORK_ORDER_ID: WO-1\nSCOPE: src/menu.py\n", "DIRECTOR/DIRECTOR_LOG.md": "DISPATCH WO-1 rev=1\n",
                                       "DIRECTOR/PO_PENDING.md": "# 待決\n", "adr/0001.md": "# 存檔格式\n"})
    u610_talk(root, "m-1", "把選單做好")
    long = "每一關存一列，欄位有時間、位置、分數和道具；讀檔時一次讀進來，改動先記在記憶體，離開時才寫回去。" * 8
    for what, tool, given in (("a file no order names", "Edit", {"file_path": str(root / "src" / "app.py"), "old_string": "x = 1", "new_string": "x = 2"}),
                              ("another mistake mended on the way", "Bash", {"command": "sed -i 's/teh/the/' README.md && python -m pytest -q"}),
                              ("a new design", "Write", {"file_path": str(root / "adr" / "0002.md"), "content": f"# 存檔改用資料庫\n\n{long}"}),
                              ("an idea", "Write", {"file_path": str(root / "DIRECTOR" / "IDEAS.md"), "content": f"# 點子\n\n- {U610_HAVE}\n- 用風向決定草的方向\n"}),
                              ("a try-out", "Write", {"file_path": str(root / "prototype" / "wind.py"), "content": '"""試做：風把球吹歪"""\n'}),
                              ("words of the game", "Write", {"file_path": str(root / "assets" / "story.md"), "content": f"# 開場\n\n{U610_HAVE}\n"}),
                              ("a question for the user", "Edit", {"file_path": str(root / "DIRECTOR" / "PO_PENDING.md"), "old_string": "# 待決", "new_string": "# 待決\n\n| 1 | 主角的帽子要哪一頂 |"})):
        told = u610_before(root, tool, given, "m-1")
        check(f"540: {what}", told == "", told)


U610_HIS = ("# 決定\n\n| 編號 | 日期 | 種類 | PO 原話 | 規則 | DECIDED_BY |\n| --- | --- | --- | --- | --- | --- |\n"
            "| PO-01 | 2026-12-01 | 原則 | 比分面板固定放在左上角不要動 | 比分面板固定放在左上角，不要移動 | PO |\n"
            "| PO-02 | 2026-12-02 | 原則 | 草地顏色照參考照片 | 草地顏色照參考照片，不要自己調亮 | PO |\n")


def test_610_540_what_goes_against_his_words(tmp):
    """His words stand beside what is about to be done; whether they are opposed is read, not guessed; his newest word counts."""
    root = u610_project(tmp, "u540h", {"DIRECTOR/PLAN.md": "# 計劃\n", "DIRECTOR/DECISION_REGISTER.md": U610_HIS})
    u610_talk(root, "h-1", "繼續做")
    register = str(root / "DIRECTOR" / "DECISION_REGISTER.md")
    change = {"file_path": register, "old_string": "比分面板固定放在左上角，不要移動", "new_string": "比分面板放在右下角"}
    told = u610_before(root, "Edit", change, "h-1")
    check("540: a decision of his is about to be changed", "H-542" in told and "PO-01" in told and "左上角" in told and "先問他" in told and "右下角" in told, told)
    check("540: short", u610_tokens(told) <= 220, u610_tokens(told))
    check("540: read, and it passes", u610_before(root, "Edit", change, "h-1") == "", "")
    plan = {"file_path": str(root / "DIRECTOR" / "PLAN.md"), "content": "# 計劃\n\n- 比分面板移到畫面右下角，不要固定在左上角\n"}
    told = u610_before(root, "Write", plan, "h-2")
    check("540: a plan beside what he said", "H-542" in told and "PO-01" in told, told)
    root = u610_project(tmp, "u540h2", {"DIRECTOR/PLAN.md": "# 計劃\n", "DIRECTOR/DECISION_REGISTER.md": U610_HIS.replace("| 比分面板固定放在左上角，不要移動 |", "| 比分面板固定放在左上角，不要移動 SUPERSEDED_BY PO-03 |")
                                        + "| PO-03 | 2026-12-20 | 原則 | 面板改到右下角 | 比分面板移到畫面右下角，不要固定在左上角 | PO |\n"})
    u610_talk(root, "h-3", "繼續做")
    told = u610_before(root, "Write", {**plan, "file_path": str(root / "DIRECTOR" / "PLAN.md")}, "h-3")
    check("540: he changed his mind since: his newest word counts", told == "", told)
    root = u610_project(tmp, "u540h3", {"DIRECTOR/PLAN.md": "# 計劃\n", "DIRECTOR/DECISION_REGISTER.md": U610_HIS + "| PO-04 | 2026-12-03 | 決定 | 停做：塑膠草地 | | PO |\n"})
    u610_talk(root, "h-4", "比分面板移到右下角好了，不要固定在左上角")
    told = u610_before(root, "Write", {**plan, "file_path": str(root / "DIRECTOR" / "PLAN.md")}, "h-4")
    check("540: he said it just now", told == "", told)
    told = u610_before(root, "Agent", {"prompt": "把外野換成塑膠草地，顏色再亮一點，做完截三張圖。"}, "h-5")
    check("540: work he stopped", "H-542" in told and "停做：塑膠草地" in told, told)


def test_610_540_a_run_that_waits_for_its_go(tmp):
    heavy = {"command": "blender -b scene.blend --python render.py"}
    root = u610_project(tmp, "u540g", {"DIRECTOR/PLAN.md": "# 計劃\n"})
    check("540: a project without a board", u610_before(root, "Bash", heavy) == "", "")
    root = u610_project(tmp, "u540g2", {"DIRECTOR/PLAN.md": "# 計劃\n", "BOARD.md": "# 放行板\n"}, {"runtime": {"hints": {"go_board": "BOARD.md"}}})
    told = u610_before(root, "Bash", heavy)
    check("540: no GO on the board", "沒有這件重工作的有效 GO" in told, told)
    check("540: and passes", u610_before(root, "Bash", heavy) == "" and u610_before(root, "Bash", {"command": "ls"}) == "", "")


def test_610_540_a_yes_to_one_thing_is_none_to_another(tmp):
    """H-185S: not whether somebody thought of it but whether he agreed: doing it again is no yes. Only his own message is."""
    root = u610_project(tmp, "u540y", {"DIRECTOR/PLAN.md": "# 計劃\n"}, {"runtime": {"hints": {"approval_patterns": [r"^\s*send_report\b"]}}})
    talk = root / "talk" / "y-1.jsonl"
    talk.parent.mkdir()
    row = lambda ident, role, text: json.dumps({"type": role, "uuid": ident, "timestamp": "2026-12-27T01:00:00Z", "sessionId": "y-1", "origin": {"kind": "human"} if role == "user" else None,  # noqa: E731
                                                "message": {"role": role, "content": text}}, ensure_ascii=False) + "\n"
    talk.write_text(row("user-0001", "user", "週報寄給小組就好") + row("asst-0001", "assistant", "老闆那邊也可以寄"), encoding="utf-8")

    def approve(ident, action):
        return subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "rule_hints.py"), "approve", "--message", ident, "--action", action, "--transcript", str(talk),
                               "--state-dir", str(root / "DIRECTOR" / ".dw_state")], capture_output=True, encoding="utf-8", errors="replace", cwd=root)
    check("540y: nothing was ever agreed to: other checks hold it", u610_before(root, "Bash", {"command": "send_report team"}, "y-1") == "", "")
    done = approve("user-0001", "send_report team")
    check("540y: his message is kept", done.returncode == 0, done.stdout + done.stderr)
    check("540y: within what he said", u610_before(root, "Bash", {"command": "send_report team"}, "y-1") == "", "")
    told = u610_before(root, "Bash", {"command": "send_report boss"}, "y-1")
    check("540y: his words, what is to be done, what is more", all(w in told for w in ("週報寄給小組就好", "send_report boss", "多出來的：boss", "問他", "其他工作照做")), told)
    for what, command in (("again", "send_report boss"), ("in a shell of its own", "bash -c 'send_report boss'"), ("behind another command", "cd out && send_report boss"), ("in two steps", "send_report team; send_report boss")):
        check(f"540y: {what}: still waits", "多出來的" in u610_before(root, "Bash", {"command": command}, "y-1"), command)
    payload = {"hook_event_name": "PreToolUse", "session_id": "y-1", "agent_id": "ag-1", "cwd": str(root), "tool_name": "Bash", "tool_input": {"command": "send_report boss"}, "transcript_path": str(talk)}
    done = subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "rule_hints.py"), "before"], input=json.dumps(payload).encode("utf-8"), capture_output=True, cwd=root)
    check("540y: a subagent waits too", "多出來的".encode("unicode_escape") in done.stdout or "多出來的" in done.stdout.decode("utf-8"), done.stdout[:300])
    for ident in ("asst-0001", "user-0099"):
        done = approve(ident, "send_report boss")
        check(f"540y: {ident} is no word of his", done.returncode == 1 and "APPROVAL_NOT_KEPT" in done.stdout, done.stdout + done.stderr)
    subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "rule_hints.py"), "approve", "--action", "send_report boss", "--words", "老闆也寄", "--scope", "這次", "--source", "PO", "--state-dir",
                    str(root / "DIRECTOR" / ".dw_state")], capture_output=True, cwd=root)
    told = u610_before(root, "Bash", {"command": "send_report boss"}, "y-1")
    check("540y: words he never said cover nothing", "找不到他說過那句" in told, told)
    with open(talk, "a", encoding="utf-8") as fh:
        fh.write(row("user-0002", "user", "好，老闆那邊也寄一份"))
    check("540y: he said yes: kept, and it runs", approve("user-0002", "send_report boss").returncode == 0 and u610_before(root, "Bash", {"command": "send_report boss"}, "y-1") == "", "")
    for what, command in (("a file in the project", "echo hi > notes.txt"), ("the tests", "python -m pytest"), ("a commit", "git commit -am x")):
        check(f"540y: {what} never waits", u610_before(root, "Bash", {"command": command}, "y-1") == "", command)


def test_610_540_the_rules_of_the_work_at_hand(tmp):
    """A rule only a reader can keep is shown in its own words when its subject is at hand, three at most; its name in a list says nothing."""
    root = u610_project(tmp, "u540r", {"DIRECTOR/PLAN.md": "# 計劃\n", "DIRECTOR/RESUME_STATE.md": "PROGRESS: x\n",
                                       "DIRECTOR/orders/WO-41_reach.md": "# WO-41 量測傳球時間\n\nWORK_ORDER_ID: WO-41\nLANG = zh-TW\n改前改後各量測一次，回報數字和誤差。\n"})
    done = subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "dw.py"), "dispatch", "DIRECTOR/orders/WO-41_reach.md", "--repo", str(root)], capture_output=True, encoding="utf-8", errors="replace", cwd=root)
    part = done.stdout.partition("這種工作的規則")[2].partition("~ CHECKED")[0]
    check("540: an order that measures gets the rules about measuring", 1 <= part.count("\n- ") <= 3 and "量測涵蓋所有方向" in part, done.stdout[-1800:])
    call = lambda command, session: u610_hook("rule_hints.py", ["event", "PreToolUse", "--repo", root], {"hook_event_name": "PreToolUse", "session_id": session, "cwd": str(root), "tool_name": "Bash", "tool_input": {"command": command}}, root)[2]  # noqa: E731
    first, second = call("curl -L -o pack.zip https://example.com/pack.zip", "r-1"), call("curl -L -o b.zip https://example.com/b.zip", "r-1")
    check("540: a download", "下載放新空目錄" in first and "H-541" not in second, (first, second))
    check("540: a command of no such subject", "H-541" not in call("ls -la src", "r-2") and "H-541" not in call('git log --grep "login page test"', "r-2"), "")
    start = u610_start(root, "compact", "r-3")
    check("540: what to do first after a compaction", start[0] == 0 and "接續後先做" in start[1] and "先唯讀蒐集" in start[1], start)


def test_610_540_said_with_the_writing_not_at_the_end(tmp):
    """What a file of the records shows by itself is said when it is written, not when the round is over."""
    root = u610_project(tmp, "u540w", {"DIRECTOR/PLAN.md": "# 計劃\n", "DIRECTOR/RESUME_STATE.md": "PROGRESS: x\n\n## TODO\n\n- [ ] 地圖\n"})
    path = root / "DIRECTOR" / "RESUME_STATE.md"
    path.write_text("PROGRESS: x\n\n## TODO\n\n- [ ] 地圖\n- [-] 換字型\n", encoding="utf-8")
    told = u610_after(root, "Bash", {"command": "python note.py"})[1]
    check("540: an item dropped without a reason", "TODO" in told and "換字型" in told, told)
    check("540: once", "換字型" not in u610_after(root, "Bash", {"command": "python note.py"})[1], "")
    log = root / "DIRECTOR" / "DIRECTOR_LOG.md"
    log.write_text("- PO 說要先做選單\n", encoding="utf-8")
    told = u610_after(root, "Write", {"file_path": str(log), "content": log.read_text(encoding="utf-8")})[1]
    check("540: the user's words without where he said them", "PO_FILE" in told and "先做選單" in told, told)
    (root / "DIRECTOR" / ".dw_state").mkdir(exist_ok=True)
    late = [{"id": "wake-5h", "at": "2020-01-01T10:00:00+08:00", "by": "x", "done": False}]
    (root / "DIRECTOR" / ".dw_state" / "wake_timers.json").write_text(json.dumps({"timers": late}), encoding="utf-8")
    code, start, out = u610_start(root)
    check("540: a timer nobody closed is said at the start", code == 0 and "TIMER_OVERDUE" in start, out)


def test_610_540_every_reminder_tool_and_rule_has_its_moment(tmp):
    registry = ki_tool_module("rules_registry", "sw610")
    check("540: the list is whole", registry.said_when_problems(TOOLS.parent) == [], registry.said_when_problems(TOOLS.parent)[:4])
    repo = tmp / "sw"
    shutil.copytree(TOOLS, repo / "tools", ignore=shutil.ignore_patterns("selftests", "__pycache__", "selftest.py"))
    book, hints = repo / "tools" / "SAID_WHEN.json", repo / "tools" / "rule_hints.py"
    whole = json.loads(book.read_text(encoding="utf-8"))
    source = hints.read_text(encoding="utf-8")
    hints.write_text(source + '\nNEW = ("H-999", "a new one")\n', encoding="utf-8")
    check("540: a new reminder without its moment", any("SAID_WHEN_MISSING reminders H-999" in p for p in registry.said_when_problems(repo)), registry.said_when_problems(repo))
    hints.write_text(source, encoding="utf-8")

    def after(change):
        data = json.loads(json.dumps(whole))
        change(data)
        book.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        return registry.said_when_problems(repo)
    check("540: said late without a reason", any("SAID_WHEN_LATE reminders H-179" in p for p in after(lambda d: d["reminders"]["H-179"].pop("why"))), "")
    check("540: a stop that comes too late has no excuse", any("SAID_WHEN_LATE reminders H-531" in p for p in after(lambda d: d["reminders"]["H-531"].update(now="stop", why="round_end"))), "")
    check("540: a stop for what is not wrong and not against his words", any("SAID_WHEN_STOP reminders H-540" in p for p in after(lambda d: d["reminders"]["H-540"].update(line="more"))), "")
    check("540: a stop for what never happened", any("SAID_WHEN_STOP reminders H-543" in p for p in after(lambda d: d["reminders"]["H-543"].pop("case"))), "")
    check("540: a rule without its moment", any("SAID_WHEN_MISSING rules T-160" in p for p in after(lambda d: d["rules"].pop("T-160"))), "")
    check("540: a tool without its moment", any("SAID_WHEN_MISSING tools dw" in p for p in after(lambda d: d["tools"].pop("dw"))), "")
    check("540: a rule under no subject is never shown", any("SAID_WHEN_UNSHOWN rules K187-B92" in p for p in after(lambda d: d["subjects"].remove(next(s for s in d["subjects"] if s["name"] == "下載")))), "")


def test_610_542_what_he_said_comes_first(tmp):
    """KI-542: he had to say the same principle five times: it was written down and never shown at the time it was of use."""
    his = ("# 決定\n\n| 編號 | 日期 | 種類 | PO 原話 | 規則 | DECIDED_BY |\n| --- | --- | --- | --- | --- | --- |\n"
           "| PO-07 | 2026-12-24 | 原則 | 不要什麼都問我，小問題不用問，大問題再問 | 小問題自己決定，大問題才問 | PO |\n"
           "| PO-08 | 2026-12-24 | 決定 | 草地顏色照參考照片 | 草地顏色照參考照片，不要自己調亮 | PO |\n")
    root = u610_project(tmp, "u542", {"DIRECTOR/PLAN.md": "# 計劃\n", "DIRECTOR/DECISION_REGISTER.md": his})
    cli = lambda name, *args: subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / name), *args], capture_output=True, encoding="utf-8", errors="replace", cwd=root)  # noqa: E731
    event = lambda tool, given, session: u610_hook("rule_hints.py", ["event", "PreToolUse", "--repo", root], {"hook_event_name": "PreToolUse", "session_id": session, "cwd": str(root), "tool_name": tool, "tool_input": given}, root)[2]  # noqa: E731
    told = event("Agent", {"prompt": "設計一套檢查流程：每一步列出小問題和大問題要問誰，寫成文件。"}, "q-1")
    check("542: his words with the date when work is handed over", "H-544" in told and "不要什麼都問我" in told and "2026-12-24" in told and "PO-07" in told, told)
    told = event("Agent", {"prompt": "把音效檔轉成單聲道。"}, "q-2")
    check("542: nothing of his is about it: quiet", "H-544" not in told, told)
    done = cli("have_it.py", "again", "PO-07")
    check("542: said again: counted", done.returncode == 0 and "times=2" in done.stdout, done.stdout + done.stderr)
    check("542: no such row", cli("have_it.py", "again", "PO-99").returncode == 2, "")
    start = u610_start(root, "startup", "q-3")
    check("542: what he had to say twice stands first at a start", "常用原則" in start[1] and start[1].index("PO-07") < start[1].index("PO-08") and start[1].count("PO-07") == 1, start[1][:1500])
    told = event("Agent", {"prompt": "把音效檔轉成雙聲道。"}, "q-4")
    check("542: work that nothing of his is about: not a word", "H-544" not in told, told)
    said = subprocess.run([sys.executable, "-I", "-X", "utf8", "-c", f"import sys; sys.path.insert(0, {str(TOOLS)!r}); sys.stdout.reconfigure(encoding='utf-8'); import request_ledger as r; "
                           f"print(r.said_before({str(root / 'DIRECTOR')!r}, '跟你說過了不要什麼都問我，小問題不用問，大問題再問')); print(r.said_before({str(root / 'DIRECTOR')!r}, '幫我把字放大'))"],
                          capture_output=True, encoding="utf-8", errors="replace").stdout.splitlines()
    check("542: he says it once more: where it stood, why it was of no use, what else", len(said) == 2 and all(w in said[0] for w in ("H-343", "PO-07", "DECISION_REGISTER.md:5", "為什麼沒用上", "同類的一起改", "again PO-07")), said)
    check("542: another message: quiet", said[-1:] == ["None"], said)


def u610_rules():
    return load_tool_240("rule_hints")


def test_610_542_one_text_with_a_limit(tmp):
    """KI-542: four things have something to say at one call: one text, three sentences, 300 characters, what goes against his words first; a sentence once in a conversation."""
    rules, state = u610_rules(), tmp / "one" / ".dw_state"
    rows = [("H-541", "這種工作要量兩次" + "，" + "字" * 60, "K-1"), ("H-544", "他說過「顏色照照片」（PO-02，2026-12-02）" + "字" * 40, "PO-02"), ("H-405", "WO-7 還沒做派工前檢查", ""),
            ("H-542", "他說過「不要移動」；這次是「移動面板」", "PO-01"), ("H-529", "PLAN.md 多了一段" + "字" * 90, "")]
    said = rules.one_text(state, "s", rows, "做地圖")
    check("542: against his words, wrong, then what is there", said.index("不要移動") < said.index("派工前檢查") < said.index("顏色照照片"), said)
    check("542: the limit", len(said) <= 300 and "另有 2 條：dw.py have" in said, (len(said), said))
    again = rules.one_text(state, "s", rows, "做地圖")
    check("542: a sentence comes once, what goes against his words each time", "不要移動" in again and "顏色照照片" not in again and "派工前檢查" not in again, again)
    check("542: nothing left, nothing said", rules.one_text(state, "s", rows[2:3]) == "" and rules.one_text(state, "s", []) == "", "")
    rules.said_anew(state, "s")
    check("542: a compaction begins again", "派工前檢查" in rules.one_text(state, "s", rows[2:3]), "")
    many = [(f"H-54{n % 4 + 1}", f"第 {n} 句" + "字" * (n * 7 % 200), str(n)) for n in range(200)]
    check("542: ten times the rows, no longer text", all(len(rules.one_text(state, f"m{n}", many[n:n + k], "x" * 500)) <= 300 for n in range(0, 150, 7) for k in (1, 5, 50)), "")


def test_610_543_what_a_tool_prints_has_a_limit(tmp):
    """KI-543: a tool prints 1,500 characters at most: its result first, what is wrong or to do next whole, the rest in a file; programs get all of it."""
    run_time = load_tool_240("_runtime")
    text = "".join(f"row {n} ok\n" for n in range(900)) + "FAIL row 77: " + "why " * 40 + "\n" + "".join(f"row {n} ok\n" for n in range(900)) + "NEXT run the check again\nRESULT: FAIL rows=1801\n"
    said = run_time.shorter(text, "out/x.txt")
    check("543: the result first, the failure and the next step whole", said.startswith("RESULT: FAIL rows=1801\nFAIL row 77: " + "why " * 40) and "NEXT run the check again" in said and "out/x.txt" in said, said[:400])
    check("543: 1,500 characters", len(said) <= 1500, len(said))
    grown = [len(run_time.shorter("".join(f"row {n} ok\n" + (f"FAIL {n} is wrong\n" if n % 9 == 0 else "") for n in range(k)) + "END\n", "out/x.txt")) for k in (1000, 10000, 100000)]
    check("543: ten times the data, no longer text", max(grown) <= 1500, grown)
    short = "a\nb\n"
    check("543: a short one is left alone", run_time.shorter(short, "x") == short, "")
    root = u610_project(tmp, "u543", {"DIRECTOR/ANTI_REPEAT_INDEX.md": "# 索引\n\n| 編號 | 結論 | 出處(檔:行) | 範圍 |\n|---|---|---|---|\n" + "".join(f"| AR-{n:03d} | 【使用者】第 {n} 件事照他說的做{'字' * 20} | a.md:{n} | x |\n" for n in range(1, 301))})
    plain = {k: v for k, v in os.environ.items() if k not in ("DW_WHOLE_OUT", "CI", "CLAUDE_CODE_SESSION_ID", "DW_SESSION_ID", "CODEX_THREAD_ID")}

    def told(**env):
        return subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / "have_it.py"), "told"], capture_output=True, encoding="utf-8", errors="replace", cwd=root, env={**plain, **env})
    done = told(DW_SESSION_ID="s-1")
    place = re.search(r"全文 \d+ 行在 (\S+?\.txt)", done.stdout)
    check("543: a tool of the project", done.returncode == 0 and len(done.stdout) <= 1500 and place and "第 300 件事" in pathlib.Path(place[1]).read_text(encoding="utf-8"), done.stdout[-600:] + done.stderr)
    second = told(DW_SESSION_ID="s-1").stdout
    check("543: the same again is one line", "和上次印的一樣" in second and len(second) < 700, second)
    check("543: another conversation gets it", "和上次印的一樣" not in told(DW_SESSION_ID="s-2").stdout, "")
    check("543: a program gets all of it", len(told(DW_WHOLE_OUT="1").stdout) > 5000, "")
    for _ in range(3):
        told(DW_SESSION_ID="s-3")
    check("543: the files do not pile up", len(list((root / "DIRECTOR" / ".dw_state" / "out").glob("*.txt"))) <= run_time.OUT_FILES + 1, "")
    for name in ("have_it", "dw", "request_ledger", "rule_hints", "rules_registry", "handoff", "gate_check", "release"):
        check(f"543: {name}.py goes out that way", "within(main" in (TOOLS / f"{name}.py").read_text(encoding="utf-8"), name)


def test_610_542_every_request_has_an_end_at_release(tmp):
    """KI-542: written down, said to be done, and a later change turned it back: the version for the user does not go out, and his words are printed. An ordinary look only tells."""
    root = p520_project(tmp / "u542r", {"src/ask.txt": "ask = big things only\n", "tests/ask.py": "import pathlib, sys\nsys.exit('big things only' not in pathlib.Path('src/ask.txt').read_text())\n",
                                        "DIRECTOR/DECISION_REGISTER.md": U610_HIS, "DIRECTOR/review.md": "看過了：第 3 頁沒有\n"})
    module, director = load_tool_240("request_ledger"), root / "DIRECTOR"
    good = "檢查 `python tests/ask.py`"

    def stops(state, proof, prove=True, due=""):
        _write_text(director / "REQUESTS.md", "# 要求\n\n| 編號 | 要求 | 在成品裡怎麼看到 | 狀態 | 證據 | 負責人 | 期限 |\n|---|---|---|---|---|---|---|\n"
                    f"| R-1 | 不要什麼都問我 | 小問題不問 | {state} | {proof} | 甲 | {due} |\n")
        p520_git(root, "add", "-A")
        p520_git(root, "commit", "-q", "--allow-empty", "-m", "x")
        found = module.look(director, None, root, "HEAD", run=prove, prove=prove, words=False)
        return [c for c in found["stops"] if c.startswith("REQUEST_")], "\n".join(found["lines"])
    check("542r: a check that runs again", stops("已生效", good)[0] == [], stops("已生效", good))
    check("542r: somebody looked and wrote it down", stops("已生效", "看過成品，紀錄 review.md")[0] == [], "")
    got = stops("已生效", "我確定做好了")
    check("542r: only a word that it is done", got[0] == ["REQUEST_NOT_PROVED"] and "不要什麼都問我" in got[1], got)
    check("542r: an ordinary look does not stop", stops("已生效", "我確定做好了", prove=False)[0] == [], "")
    check("542r: not done, nobody asked him", stops("未生效", "", due="2099-01-01")[0] == ["REQUEST_NOT_AGREED"], "")
    check("542r: he agreed that it waits", stops("未生效", "他同意延後 PO-02", due="2099-01-01")[0] == [], "")
    check("542r: his later words took its place", stops("不做", "被 PO-01 取代")[0] == [], "")
    check("542r: put aside without him", stops("不做", "太麻煩")[0] == ["REQUEST_NOT_AGREED"], "")
    _write_text(root / "src/ask.txt", "ask = everything\n")
    got = stops("已生效", good)
    check("542r: done, and a later change turned it back", "REQUEST_CHECK_FAILED" in got[0], got)
    have = load_tool_240("have_it")
    near = have.his_about_file(director, root, root / "src/ask.txt")
    _write_text(director / "REQUESTS.md", (director / "REQUESTS.md").read_text(encoding="utf-8").replace("小問題不問", "src/ask.txt 只列大事"))
    near = have.his_about_file(director, root, root / "src/ask.txt")
    check("542r: his request that this file is about, also when it is done", [r[0] for r in near] == ["R-1"] and have.his_about_file(director, root, root / "src/b.txt") == [], near)
    have.said_again(director, "PO-01")
    check("542r: how often he had to say it again", module.said_again_times(director, root)[0] == 1, module.said_again_times(director, root))
    p520_git(root, "tag", "-f", "v9.9.0")
