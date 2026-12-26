"""6.1.0 KI-511: what the user decided or corrected is in front of the model when a conversation starts, whole. Loaded by tools/selftest.py."""

I610_INDEX = """# 索引

| 編號 | 結論 | 出處(檔:行) | 範圍 |
|---|---|---|---|
| AR-001 | 【使用者】故事模式不做 | a.md:1 | 主線 |
| AR-002 | 【查證】音樂不循環 | b.md:1 | 聲音 |
| AR-003 | 【總監】先做選單【使用者】字要大 | c.md:1 | 選單 |
| AR-004 | 【使用者】按鈕用紅色 SUPERSEDED_BY AR-005 | d.md:1 | 選單 |
| AR-005 | 【使用者】按鈕用藍色 | d.md:2 | 選單 |

| 編號 | 使用者原話 | 規則 | 再犯次數 | 自動檢查 |
|---|---|---|---|---|
| US-01 | 我說過不要自己做手套 | 手套用現成的 | 2 | 無 |
| US-02 | <原話> | <以後怎麼做> | 1 | 無 |
"""
I610_REGISTER = """## A
| ID | 日期時間 | PO 原話 | 總監解讀 | 為什麼 | 來源 | 種類（一次性／原則） | 狀態 |
|---|---|---|---|---|---|---|---|
| PO-01 | 1 | 測試不用排隊 | x | x | x | 原則 | ACTIVE |
| PO-02 | 1 | 這次先用舊圖 | x | x | x | 一次性 | ACTIVE |
| PO-03 | 1 | 首頁放照片 | x | x | x | 原則 | SUPERSEDED_BY PO-04 |

## E
| ID | 日期時間 | 規則 | KIND | REASON | SCOPE | DECIDED_BY | REVIEW_AT | 狀態 |
|---|---|---|---|---|---|---|---|---|
| RULE-01 | 1 | 不付費 | SAFETY_FLOOR | x | x | PO（PO-01） | x | ACTIVE |
| RULE-02 | 1 | 圖先不做動畫 | TASTE_OR_PHASE | x | x | 總監 | x | ACTIVE |
"""


def i610_project(tmp, name, index=I610_INDEX, register=I610_REGISTER, config="{}"):
    root = tmp / name
    f502_write(root, {"DIRECTOR/director_work.json": config, "DIRECTOR/DIRECTOR_LOG.md": "# log\n", "DIRECTOR/ANTI_REPEAT_INDEX.md": index,
                      "DIRECTOR/DECISION_REGISTER.md": register, "DIRECTOR/RESUME_STATE.md": "PROGRESS: a\nDOING: b\nNEXT_STEP: c\nCOMMS: d\n"})
    return root


def test_i610_511_who_said_it_decides_what_is_told(tmp):
    """The user's rows go in whole and in his meaning only; what was found out, what holds for once, what was replaced and a blank row do not."""
    root = i610_project(tmp, "i610 rows")

    def wrong(have):
        his, rest, index = have.told_rows(root / "DIRECTOR")
        got = {key: what for key, what, _, _ in his}
        want = {"AR-001": "故事模式不做", "AR-003": "字要大", "AR-005": "按鈕用藍色", "US-01": "手套用現成的", "PO-01": "測試不用排隊", "RULE-01": "不付費"}
        text = have.told_text(his, rest, index) or ""
        return [w for w in (got != want and f"rows {got}", rest != ["AR-002"] and f"rest {rest}", not text.splitlines()[1].startswith("US-01（犯過 2 次）") and text,
                            "另有 1 條" not in text and "the others are not counted") if w]
    check("i610 511 who said it decides", not (left := wrong(load_tool_240("have_it"))), left)
    for what, old, new in (("a replaced one", ' or re.search(r"SUPERSEDED_BY\\s+[A-Z]+-\\d", " ".join(cells))', ""),
                           ("what was found out counts as his", "mine = words or TOLD_MARK in said", "mine = True"),
                           ("once counts for ever", 'mine = cell("種類") == "原則" or', 'mine = cell("種類") or'),
                           ("what he said again is not first", "key=lambda r: r[2] < 2)", "key=lambda r: 0)")):
        module = mutant(TOOLS / "have_it.py", [(old, new)], "i610rows")
        if module:
            killed(f"i610 511 {what}", wrong(module))


def test_i610_511_nothing_is_dropped_in_silence(tmp):
    """A long index: what does not fit is named, a row that is cut says where the whole of it stands, and `told` prints all."""
    rows = "".join(f"| AR-{n:03d} | 【使用者】第 {n} 件事照他說的做，{'字' * (400 if n == 3 else 30)} | a.md:{n} | x |\n" for n in range(1, 121))
    root = i610_project(tmp, "i610 long", "| 編號 | 結論 | 出處(檔:行) | 範圍 |\n|---|---|---|---|\n" + rows)

    def wrong(have):
        his, rest, index = have.told_rows(root / "DIRECTOR")
        text = have.told_text(his, rest, index)
        there = [key for key, *_ in his if key in text]
        cut = next(line for line in text.splitlines() if line.startswith("AR-003"))
        return [w for w in (len(there) != 122 and f"named {len(there)} of 122", len(text.split("~ 還有")[0]) > 2500 and f"{len(text)} long", "ANTI_REPEAT_INDEX.md:5" not in cut and cut) if w]
    check("i610 511 all are there or named", not (left := wrong(load_tool_240("have_it"))), left)
    module = mutant(TOOLS / "have_it.py", [("            over.append(key)\n", "            pass\n")], "i610long")
    if module:
        killed("i610 511 left out in silence", wrong(module))
    code, out = run("have_it.py", "told", "--director", root / "DIRECTOR")
    check("i610 511 told prints every one whole", code == 0 and all(f"第 {n} 件事" in out for n in range(1, 121)) and "字" * 400 in out and "放不下" not in out, out[-400:])


def test_i610_511_told_once_and_after_a_compaction(tmp):
    """Whole at the first message, nothing at the second, only the changed row after a change, whole again after a compaction; a subagent gets none."""
    root = i610_project(tmp, "i610 when")
    index = root / "DIRECTOR/ANTI_REPEAT_INDEX.md"
    say = lambda module, session="s1", **more: "\n".join(module.prompt_lines({"session_id": session, "cwd": str(root), "prompt": "做選單", **more}))  # noqa: E731
    start = lambda tool, *args, **call: subprocess.run([sys.executable, "-I", "-X", "utf8", str(TOOLS / tool), *map(str, args)],  # noqa: E731
                                                       input=json.dumps(call).encode(), capture_output=True, timeout=120).stdout.decode("utf-8")
    language, resume = load_tool_240("lang_check"), ("resume_inject.py", "--file", root / "DIRECTOR/RESUME_STATE.md")
    first, second = say(language), say(language)
    check("i610 511 the first message brings all, the second none", "故事模式不做" in first and "不付費" in first and "使用者定過" not in second, (first, second))
    check("i610 511 a subagent gets none", "使用者定過" not in say(language, "s2", agent_id="x"))
    index.write_text(index.read_text(encoding="utf-8").replace("按鈕用藍色", "按鈕用綠色"), encoding="utf-8")
    changed = say(language)
    check("i610 511 later only what changed", "按鈕用綠色" in changed and "剛改" in changed and "故事模式不做" not in changed, changed)
    check("i610 511 and that once", "使用者定過" not in say(language))
    index.write_text(index.read_text(encoding="utf-8").replace("故事模式不做", "故事模式不做 SUPERSEDED_BY AR-009"), encoding="utf-8")
    gone = say(language)
    check("i610 511 one that no longer holds is taken back", "不再算數" in gone and "AR-001" in gone and "AR-005" not in gone, gone)
    index.write_text(index.read_text(encoding="utf-8").replace(" SUPERSEDED_BY AR-009", ""), encoding="utf-8")
    check("i610 511 and comes back when it holds again", "AR-001 故事模式不做" in say(language))
    check("i610 511 going on in the same conversation says nothing", "使用者定過" not in start(*resume, source="resume", session_id="s1"))
    check("i610 511 after a compaction all again", "故事模式不做" in start(*resume, source="compact", session_id="s1"))
    check("i610 511 and the next message does not repeat it", "使用者定過" not in say(language))
    hook = ("handoff.py", "takeover", "--hook", "--director", root / "DIRECTOR")
    check("i610 511 a new conversation without a message hook", "故事模式不做" in start(*hook, source="startup", session_id="s3"))
    check("i610 511 which its first message does not repeat", "使用者定過" not in say(language, "s3"))
    notices, state = load_tool_240("notices"), root / "DIRECTOR/.dw_state"
    broken = mutant(TOOLS / "notices.py", [('        if book.get("mark") == mark:\n', '        if False:\n'), ('None if before is None else', 'None if True else')], "i610when")
    if broken:
        broken.told(state, "s4")
        killed("i610 511 all again at every message", bool(broken.told(state, "s4")))
    check("i610 511 no list, no error", notices.told(tmp / "nowhere/.dw_state", "s") == [])


def test_i610_511_other_indexes(tmp):
    """An index somewhere else, one in which nobody wrote who said it (told once to the project), and a blank one."""
    notices = load_tool_240("notices")
    root = i610_project(tmp, "i610 named", index="", register="", config=json.dumps({"have_it": {"lessons": "rules/OLD.md"}}))
    f502_write(root, {"DIRECTOR/rules/OLD.md": I610_INDEX})
    state = root / "DIRECTOR/.dw_state"
    check("i610 511 the index the settings name", "故事模式不做" in "".join(notices.told(state, "a")) and notices.told(state, "a") == [])
    f502_write(root, {"DIRECTOR/rules/OLD.md": I610_INDEX.replace("故事模式不做", "故事模式不做了")})
    check("i610 511 a change in it is seen", "故事模式不做了" in "".join(notices.told(state, "a")))
    root = i610_project(tmp, "i610 nobody", re.sub("【[^】]*】", "", I610_INDEX.split("\n\n| 編號 | 使用者原話")[0]) + "\n", "")
    state = root / "DIRECTOR/.dw_state"
    said = [notices.told(state, s) for s in ("a", "a", "b", "c")]
    check("i610 511 nobody wrote who said it: once to the project", "都沒標是誰說的" in "".join(said[0]) and said[1:] == [[], [], []], said)
    root = i610_project(tmp, "i610 blank", (TOOLS.parent / "templates/ANTI_REPEAT_INDEX.md").read_text(encoding="utf-8"),
                        (TOOLS.parent / "templates/DECISION_REGISTER.md").read_text(encoding="utf-8"))
    check("i610 511 the templates as they come say nothing", notices.told(root / "DIRECTOR/.dw_state", "a") == [], load_tool_240("have_it").told_rows(root / "DIRECTOR"))
