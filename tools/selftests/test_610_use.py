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
    """KI-529: at the start and after a compaction the model gets the subjects, short, and first how many moments are wired."""
    root = u610_project(tmp, "u529s", {"DIRECTOR/RESUME_STATE.md": "PROGRESS: 1\nDOING: a\nNEXT_STEP: b\nCOMMS: none\n"})
    u610_wire(root, "start", "compact", "add")
    code, told, _ = u610_start(root)
    lines = told.splitlines()
    first = next((n for n, line in enumerate(lines) if line.startswith("DW ") and " 已接 " in line), None)
    check("529: the start says the moments first", code == 0 and first is not None and "已接 3/5 " in lines[first] and "派工前、停下前還沒有" in lines[first], told[-900:])
    text = "\n".join(lines[first or 0:])
    check("529: then how to ask, and the subjects", 'dw.py" have "' in text and "發想更好的做法" in text and "記教訓" in text, text)
    check("529: short", len(text) <= load_tool_240("have_it").START_MOST and u610_tokens(text.replace(TOOLS.as_posix(), "DIRECTOR/tools")) <= 430, (len(text), u610_tokens(text)))
    check("529: once a conversation", " 已接 " not in u610_start(root, "resume")[1], None)
    check("529: again after each compaction", all(u610_start(root, "compact")[1].count(" 已接 3/5 ") == 1 for _ in range(2)), None)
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
    check("540: three ways on", all(w in told for w in ("用現成的", "改原來那條", "真的不一樣", "再寫一次就放行")), told)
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
