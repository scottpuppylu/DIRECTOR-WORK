"""6.0.0 KI-468, KI-478: a verdict form that asks what is missing gets a reminder while it is blank; the user's own words of the aim stay."""


def test_b20_missing_line_of_a_verdict(tmp):
    """The blank or untouched line of the form is a reminder, never a failure; an answer, NONE and a verdict from before the line say nothing."""
    module, form = load_tool_240("gate_check"), (TOOLS.parent / "templates" / "GATE_VERDICT.md").read_text(encoding="utf-8")
    line = next(x for x in form.splitlines() if x.startswith("- 少了什麼"))
    said = {}
    for name, text in {"form": line, "blank": "- 少了什麼：", "half": "- 少了什麼:   ", "answer": "- 少了什麼：訂單頁沒有退款", "none": "- 少了什麼：NONE", "quoted": "- 少了什麼：<b> 標籤沒關", "old": "- P2：", "talk": "他問少了什麼："}.items():
        for ending in ("\n", "\r\n"):
            notes = []
            problems = module.check_verdict(f"## C. 問題{ending}{text}{ending}{ending}## F. 停止狀態{ending}NO MERGE{ending}", notes)
            said[name, ending] = any("MISSING_NOT_SAID" in n for n in notes)
            check(f"b20 missing {name} is never a problem of its own", not any("MISSING_NOT_SAID" in p for p in problems), problems)
    want = {(name, ending): name in ("form", "blank", "half") for name, ending in said}
    check("b20 missing: reminded only while the form asks and nobody answered", said == want, said)


def test_b20_aim_in_the_users_words():
    """PURPOSE.md keeps both sentences of the user as he said them, and every round the Director reads that he thinks before each step."""
    aim = (TOOLS.parent / "PURPOSE.md").read_text(encoding="utf-8").split("\n## 目的\n", 1)[-1].split("\n## ", 1)[0]
    for words in ("最省額度最高效最省時間產出超越理想符合需求的高品質成果",
                  "因為我們的目標就是專案的上限取決於智能體的上限，不能取決於po的上限，除非po的上限更高我們另當別論，反正我說過很重要的都要放到dw6.0.0"):
        check(f"b20 aim: his words are kept: {words[:12]}", words in aim, aim[:300])
    line = next(x for x in (TOOLS.parent / "docs" / "01_roles_authority.md").read_text(encoding="utf-8").splitlines() if x.startswith("- **總監**"))
    check("b20 aim: the Director's line says to think before each step", "每一步" in line and "更好的做法" in line, line)
