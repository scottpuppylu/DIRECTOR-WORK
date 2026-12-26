"""6.1.0 KI-515: a check goes by facts, never by what the words seem to mean. Each group has the wrong answers the audit found (the same thing said in
Chinese, English, Japanese or in other words must give one answer) and, beside them, the real problem the old word list caught, still caught by a fact."""


def w610_order(root, name="WO-001-a.md", scope="src/**", ac=None, extra=""):
    text = ORDER.format(base="abc123").replace("- src/**\n", f"- {scope}\n") + extra
    return _write_text(root / name, text if ac is None else text.replace("| AC-1 | parser accepts empty input | run test_parser | exit 0 | | | |", ac))


def test_610_words_what_an_order_names(tmp):
    """A1: SCOPE, FORBIDDEN and REQUIRED_CHANGES name a file, a folder or a glob; an entry that names none fails in every language. A word such as
    `etc.` inside a sentence or a name fails nothing."""
    root = tmp / "w610_order"
    root.mkdir()
    subprocess.run(["git", "init", "-q"], cwd=root, check=True, capture_output=True)
    (root / "assets").mkdir()
    code_of = lambda **more: run("gate_check.py", "--order", w610_order(root, **more), cwd=root)  # noqa: E731
    for name, scope in {"zh": "相關檔案", "zh sentence": "其他必要的檔案", "en": "whatever is needed", "en word": "tbd", "ja": "関連ファイル", "es": "los archivos necesarios",
                        "after a glob": "src/** etc.", "after a folder": "app/ 等等", "case": "視情況"}.items():
        code, out = code_of(scope=scope)
        check(f"610 a1 {name}: names no file, told how to write it", code == 1 and f"SCOPE: vague entry: {scope}" in out and "反引號" in out, out[-600:])
    for name, scope in {"a folder that is there": "assets", "a new folder": "新功能/", "a name with a word of the old list": "docs/適當/**", "exactly this name": "`相關檔案`",
                        "a note": "src/**（新）", "spaces": "docs/my notes.md", "a comment": "src/**  # 等等", "nothing": "NONE"}.items():
        code, out = code_of(scope=scope)
        check(f"610 a1 {name}: fine", code == 0 and "vague" not in out, out[-600:])
    code, out = code_of(extra="\nThe samples are read from `parts/a.csv`.\n", scope="parts")
    check("610 a1 a folder the order names elsewhere: fine", code == 0, out[-600:])
    gate = mutant(TOOLS / "gate_check.py", [("            if not names_place(item, text, roots):", "            if False:")], "w610_place")
    if gate is not None:
        killed("610 a1 the entry", not any("vague entry" in p for p in gate.check_order(w610_order(root, scope="関連ファイル").read_text(encoding="utf-8"), [])))
    wrong_disk = mutant(TOOLS / "gate_check.py", [("    return any((root / bare).exists() for root in roots) or", "    return")], "w610_disk")
    if wrong_disk is not None:
        killed("610 a1 the disk", any("vague entry" in p for p in wrong_disk.check_order(w610_order(root, scope="assets").read_text(encoding="utf-8"), [], [root])))


def test_610_words_what_a_row_is_checked_by(tmp):
    """A1: an AUTO row with nothing anybody could compare fails; words of the old list in a row with something to compare do not. A row a person looks at is
    never stopped for its words."""
    root = tmp / "w610_rows"
    root.mkdir()
    row = lambda *cells: "| AC-1 | " + " | ".join(cells) + " | | | |"  # noqa: E731
    look = lambda ac, extra="": run("gate_check.py", "--order", w610_order(root, ac=ac, extra=extra), cwd=root)  # noqa: E731
    for name, cells in {"the words on the button": ("最後一項的文字改成「其他等等」", "打開選單看", "看到「其他等等」"), "in Japanese": ("最後の項目を『その他など』にする", "メニューを開く", "『その他など』が見える"),
                        "in English": ('the last item reads "Other etc."', "open the menu", 'it reads "Other etc."'), "a number": ("適當的留白", "量左右", "左右各 24 px")}.items():
        code, out = look(row(*cells))
        check(f"610 a1 row, {name}: fine", code == 0, out[-600:])
    vague = {"zh": ("適當處理輸入", "看一下", "品質要好"), "other words": ("看起來怪的地方順一順", "看一下", "順了"), "en": ("handle errors properly", "look at it", "works well"),
             "ja": ("変なところを直す", "見てみる", "きれいになる"), "a mark for a result says nothing": ("handle errors properly", "look at it", "PASS")}
    for name, cells in vague.items():
        code, out = look(row(*cells))
        check(f"610 a1 row, {name}: nothing to check it by", code == 1 and "AC-1: nothing to check it by" in out and "REVIEW" in out, out[-600:])
        check(f"610 a1 row, {name}: a command of its own settles it", look(row(*cells), '\nCHECKS:\n- AC-1: ["python", "-m", "unittest"]\n')[0] == 0)
    for cell in ("TBD", "todo"):
        code, out = look(row("最後一項改成「其他」", "打開選單看", cell))
        check(f"610 a1 row, only {cell}: not written yet", code == 1 and f"AC-1 expected: not written yet: {cell}" in out, out[-600:])
    gate = load_tool_240("gate_check")
    typed = "| ID | 類型 | 要求 | 驗證方法 | 預期 |\n|---|---|---|---|---|\n| AC-1 | {} | 看起來舒服 | 總監看 | 舒服 |\n"
    said = {kind: any("nothing to check it by" in p for p in gate.check_order(typed.format(kind), [])) for kind in ("AUTO", "REVIEW", "PO")}
    check("610 a1 row, a person looks: not stopped", said == {"AUTO": True, "REVIEW": False, "PO": False}, said)
    without = mutant(TOOLS / "gate_check.py", [("and not SEEN.search(said):", "and False:")], "w610_seen")
    if without is not None:
        killed("610 a1 row", not any("nothing to check it by" in p for p in without.check_order(typed.format("AUTO"), [])))
