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
