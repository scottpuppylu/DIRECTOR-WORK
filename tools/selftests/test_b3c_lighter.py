"""6.0.0 乙3c the same answers with less work (KI-387, 389-391, 393, 401, 407)."""


def test_b3c_no_git_is_not_asked(tmp):
    """KI-387: a folder that git has nothing to say about costs no git process; a bare repository is still asked about, and a machine without
    git can hand over a project that is no checkout (B14)."""
    plain, bare = tmp / "b3c_plain" / "sub", tmp / "b3c_bare"
    plain.mkdir(parents=True)
    for name in ("objects", "refs"):
        (bare / name).mkdir(parents=True)
    (bare / "HEAD").write_text("ref: refs/heads/main\n", encoding="utf-8")
    consent, asked = load_tool_240("consent"), []

    def git(call, **kw):
        asked.append(call[2])
        return types.SimpleNamespace(returncode=0, stdout=str(bare).encode("utf-8"))
    consent.subprocess = types.SimpleNamespace(run=git, SubprocessError=subprocess.SubprocessError)
    check("b3c 387 no repository above: git is not started", consent.git_folder(plain) is None and not asked, asked)
    check("b3c 387 a bare repository: git is asked", consent.git_folder(bare) == bare and asked == [str(bare)], asked)
    handoff = load_tool_240("handoff")
    handoff.shutil = types.SimpleNamespace(which=lambda name: None)

    def none(*a, **k):
        raise FileNotFoundError("git")
    handoff.subprocess = types.SimpleNamespace(run=none)
    check("b3c B14 no git and no checkout: nothing to list", handoff.default_repo(plain) == [])
    (plain.parent / ".git").mkdir()
    try:
        said = handoff.default_repo(plain)
    except handoff.Invalid as error:
        said = str(error)
    check("b3c B14 no git, but it is a checkout: said, not read as clean", "did not start" in str(said), said)
