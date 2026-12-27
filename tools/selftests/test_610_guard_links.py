"""6.1.0 KI-598, the guard: a delete is judged by where the thing really lies, not only by how the line spells it. A link in a scratch folder led into a
project and the delete of its files was not asked about (6.0.1 too); a project opened through a link on another disk had every delete end in an error."""
import tempfile


@contextlib.contextmanager
def g598_system_temp(top):
    kept, tempfile.tempdir = tempfile.tempdir, str(top)
    try:
        yield
    finally:
        tempfile.tempdir = kept


def g598_file(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("x = 1\n", encoding="utf-8")
    return path


def test_610_598_guard_a_link_in_a_scratch_folder(tmp):
    """The test itself lies in a folder called Temp or tmp, where every name would do: here my_pad and other_pad are the scratch folders by name."""
    top = pathlib.Path(os.path.realpath(tmp)) / "g598"
    pad, other, repo, disk, links = top / "my_pad", top / "other_pad", top / "repo", top / "disk", []
    for path in (pad / "a.txt", pad / "dir/b.txt", other / "c.txt", repo / "src/app.py", repo / "src/__pycache__/app.pyc", repo / "DIRECTOR/DIRECTOR_LOG.md", disk / "d.txt", top / "far/f.txt"):
        g598_file(path)
    git225(repo, "init", "-q")

    def link(at, to):
        why = ki329_link(at, to)
        links.append(at)
        return skip("598 guard link", why) if why else True
    (pad / "many" / "one").mkdir(parents=True)
    try:
        if not all([link(pad / "in", repo), link(pad / "many/one/in", repo), link(pad / "over", other), link(top / "temp_link", disk), link(repo / "my_pad", repo / "src")]):
            return
        gone = g598_file(top / "gone/x.txt").parent
        link(pad / "broken", gone)
        shutil.rmtree(gone)
        try:
            os.symlink(repo / "src/app.py", pad / "file.py")
            links.append(pad / "file.py")
        except OSError as error:  # Windows without the right to make one
            skip("598 guard link to a file", str(error))
        guard, p, r = load_tool_240("hook_guard"), pad.as_posix(), repo.as_posix()
        guard.DELETE_CHECK["skip"] = ["**/my_pad/**", "**/other_pad/**", "**/__pycache__/**"]
        guard.DELETE_CHECK["shared"] = []

        def asked(command, tool="Bash", cwd=repo):
            return guard.asks_first({"session_id": "s-598-guard", "cwd": str(cwd), "tool_name": tool, "tool_input": {"command": command}}) is not None
        stops = [f'rm "{p}/in/src/app.py"', f'rm -rf "{p}/in/src"', f'rm -rf "{p}/in"', f'rm -rf "{p}/in/"', f'rm {p}/in/src/*.py', f'rm {p}/*/src/app.py', f'rm {p}/many/*/in/src/app.py', f'rm {p}/in/$NAME',
                 f'rm "{p}/a.txt" "{p}/in/src/app.py"', f'rm "{p}/over/../in/src/app.py"', f'L={p}/in; rm "$L/src/app.py"', "rm my_pad/app.py", f'cd "{p}" && rm in/src/app.py', f'rm "{r}/src/app.py"',
                 f'find "{p}/in/src" -name "*.py" -delete']
        goes = [f'rm "{p}/a.txt"', f'rm -rf "{p}/dir"', f'rm {p}/*.txt', f'rm {p}/dir/*', f'rm "{p}/over/c.txt"', f'rm "{p}/broken"', f'rm "{p}/not_there.txt"', "rm -rf */__pycache__", f'rm {p}/*/b.txt', f'rm -rf {p}/*/no_such_name',
                "rm -rf src/__pycache__", 'rm -rf "$SOMEWHERE/my_pad/x"', f'rm {p}/$NAME']
        if (pad / "file.py").is_symlink():
            goes.append(f'rm "{p}/file.py"')
            stops.append(f'shred "{p}/file.py"')
        with g598_system_temp(top / "far"):
            left = [c for c in stops if not asked(c)]
            check(f"598 guard: a link leads out of the scratch folder: asked ({len(stops)})", not left, left)
            left = [c for c in goes if asked(c)]
            check(f"598 guard: what lies in a scratch folder: not asked ({len(goes)})", not left, left)
            check("598 guard: PowerShell the same", asked(f"Remove-Item -Recurse -Force '{p}/in/src'", "PowerShell") and not asked(f"Remove-Item -Force '{p}/a.txt'", "PowerShell"))
        guard.DELETE_CHECK["skip"] = ["**/temp_link/**"]
        with g598_system_temp(top / "temp_link"):
            check("598 guard: the temporary folder of the system is a link itself", not asked(f'rm "{(top / "temp_link/d.txt").as_posix()}"'))
        with g598_system_temp(top / "far"):
            check("598 guard: another link of such a name is not", asked(f'rm "{(top / "temp_link/d.txt").as_posix()}"'))
    finally:
        for at in links:
            if os.path.lexists(at):
                os.unlink(at) if at.is_symlink() else ki329_unlink(at)
    check("598 guard: nothing of the project went", (repo / "src/app.py").is_file() and (disk / "d.txt").is_file())


def test_610_598_guard_the_line_it_prints(tmp):
    """The way to the recycle folder names the file from where the line runs, and works there."""
    top = pathlib.Path(os.path.realpath(tmp)) / "g598"
    repo, guard = top / "away/repo", load_tool_240("hook_guard")
    g598_file(repo / "DIRECTOR/DIRECTOR_LOG.md")
    git225(repo, "init", "-q")
    guard.DELETE_CHECK["skip"] = []
    ways = {"whole": repo, "link": top / "link", "link to src": top / "link_to_src"}
    (repo / "src").mkdir()
    talk = g598_file(top / "host/projects/p/s-598-guard.jsonl")  # with it the program knows that no other conversation uses the file
    talk.write_text(json.dumps({"type": "user", "timestamp": "2026-12-27T01:00:00.000Z", "cwd": str(repo), "message": {"role": "user", "content": "go on"}}) + "\n", encoding="utf-8")
    for how, leads in (("link", repo), ("link to src", repo / "src")):
        why = ki329_link(ways[how], leads)
        if why:
            skip(f"598 guard {how}", why)
            del ways[how]
    try:
        for how, cwd in ways.items():
            for said in ("a relative name", "a whole name"):
                file = g598_file(repo / "src/new.py")
                near = "new.py" if how == "link to src" else "src/new.py"
                name = near if said == "a relative name" else (cwd / near).as_posix()
                found = guard.asks_first({"session_id": "s-598-guard", "cwd": str(cwd), "transcript_path": str(talk), "tool_name": "Bash", "tool_input": {"command": f'rm "{name}"'}})
                line = re.search(r'"([^"\n]*delete_guard\.py)" --trash (\S+)$', found[2] if found else "", re.M)
                check(f"598 guard {how}, {said}: named from where it runs", line is not None and line[2] == near, found and found[2][:600])
                done = subprocess.run([sys.executable, "-I", "-X", "utf8", line[1], "--trash", line[2]], cwd=cwd, capture_output=True, encoding="utf-8", errors="replace", timeout=120) if line else None
                check(f"598 guard {how}, {said}: and it moves the file", done is not None and done.returncode == 0 and not file.exists() and (repo / ".dw_trash").is_dir(), done and done.stdout + done.stderr)
    finally:
        for how in ("link", "link to src"):
            if how in ways:
                ki329_unlink(ways[how])
    if os.name == "nt":
        there, here = "Q" ":/p/src/new.py", "R" ":/open"  # two made-up disks
        check("598 guard: on another disk the whole name, no error", guard.near_name(there, here) == there, guard.near_name(there, here))
