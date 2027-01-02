//! The whole road on throw-away projects, where no Python can be found: install, health, a new version, back; an install that is cut off at every change; and each thing
//! health looks at, broken once and then taken out of the list. Needs the program dw beside it: cargo build -p dw.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // a test that ends here has failed
use dw_care::{disk, health};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CARE: &str = env!("CARGO_BIN_EXE_dw-care");
const PLATFORMS: [&str; 4] = ["cld", "cdx", "agy", "dsh"];

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.into() }
}

fn built(name: &str) -> PathBuf {
    let path = Path::new(CARE).parent().unwrap().join(name);
    assert!(path.is_file(), "{} is not built: cargo build -p dw", path.display());
    path
}

/// A PATH on which everything is but Python and the real Codex.
fn no_python(at: &Path) -> std::ffi::OsString {
    if cfg!(windows) {
        let all = std::env::split_paths(&std::env::var_os("PATH").unwrap()).filter(|p| !["python.exe", "python3.exe", "py.exe", "codex.exe", "codex.cmd"].iter().any(|n| p.join(n).exists())).collect::<Vec<_>>();
        return std::env::join_paths(all).unwrap();
    }
    let bin = at.join("bin");
    fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    for folder in std::env::split_paths(&std::env::var_os("PATH").unwrap()) {
        for file in fs::read_dir(folder).into_iter().flatten().flatten() {
            if !["py", "codex"].iter().any(|n| file.file_name().to_string_lossy().starts_with(n)) {
                let _ = std::os::unix::fs::symlink(file.path(), bin.join(file.file_name()));
            }
        }
    }
    bin.into_os_string()
}

struct Lab {
    base: PathBuf,
    root: PathBuf,
    path: std::ffi::OsString,
}

impl Lab {
    /// The name has a blank and letters that are not ASCII: both break quoting first.
    fn new(name: &str) -> Lab {
        let base = std::env::temp_dir().join(format!("dw care {name} 專案 {}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("p");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(base.join("home")).unwrap();
        let lab = Lab { path: no_python(&base), base, root };
        lab.git(&["init", "-q", "-b", "main"]);
        lab.git(&["config", "core.excludesFile", ".git/none"]); // not what this computer ignores everywhere
        fs::write(lab.root.join("a.txt"), "1\n").unwrap();
        lab.git(&["add", "a.txt"]);
        lab.git(&["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "a"]);
        lab
    }
    fn git(&self, words: &[&str]) {
        assert!(Command::new("git").arg("-C").arg(&self.root).args(words).output().unwrap().status.success(), "git {words:?}");
    }
    fn care(&self, words: &[&str], stop_at: u32) -> Output {
        let mut c = Command::new(CARE);
        let path = std::env::join_paths([self.base.join("codex")].into_iter().chain(std::env::split_paths(&self.path))).unwrap();
        c.args(words).arg("--project").arg(&self.root).env("PATH", path).env("CODEX_HOME", self.base.join("home/.codex")).env("HOME", self.base.join("home")).env("USERPROFILE", self.base.join("home")).env("DW_CARE_STOP_AT", stop_at.to_string());
        c.output().unwrap()
    }
    /// A Codex of ours, whose user has done so much: folder (not even that one trusted), untrusted, modified, disabled, trusted; junk: it does not answer.
    fn codex(&self, trust: &str) {
        let bin = self.base.join("codex");
        fs::create_dir_all(&bin).unwrap();
        if !bin.join(exe("codex")).exists() {
            fs::copy(built(&format!("examples/{}", exe("stand_in"))), bin.join(exe("codex"))).unwrap();
        }
        fs::write(bin.join("trust"), trust).unwrap();
    }
    /// A conversation of the platform has asked dw something.
    fn talked(&self) {
        fs::create_dir_all(self.root.join("DIRECTOR/dw/sessions")).unwrap();
        fs::write(self.root.join("DIRECTOR/dw/sessions/real"), self.uses()).unwrap();
    }
    fn look(&self, platform: &str) -> Vec<health::Found> {
        health::look(&health::Look { at: &self.place(), platform, home: None, codex: None }, "")
    }
    fn ok(&self, words: &[&str]) -> String {
        let done = self.care(words, 0);
        let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
        assert!(done.status.success(), "{words:?}: {said}");
        said
    }
    /// A pack as dw-pack makes it, whose checks are a program of their own. HOW: what its check does.
    fn pack(&self, platform: &str, version: &str, how: &str) -> String {
        self.pack_of(platform, version, how, &fs::read(built(&exe("dw"))).unwrap())
    }
    /// PROGRAM: what stands in the pack as dw; the list of the pack agrees with it.
    fn pack_of(&self, platform: &str, version: &str, how: &str, program: &[u8]) -> String {
        let pack = self.base.join(format!("pack {platform} {version} {how}"));
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        files.insert(exe("dw"), program.to_vec());
        files.insert("VERSION".into(), version.into());
        files.insert(format!("tools/{}", exe("stand_in")), fs::read(built(&format!("examples/{}", exe("stand_in")))).unwrap());
        files.insert("tools/EDITION.json".into(), json!({"id": platform, "platform": platform}).to_string().into());
        if how == "deaf" {
            files.insert("tools/deaf".into(), Vec::new()); // also where the settings are those of the version before
        }
        if let Some(ms) = how.strip_prefix("slow") {
            files.insert("tools/slow".into(), ms.into());
        }
        for name in ["BRIEF", "REQUESTS", "DECISION_REGISTER", "PO_PENDING"] {
            files.insert(format!("tools/templates/{name}.md"), format!("{name}\n").into());
        }
        files.insert("tools/templates/RESUME_STATE.md".into(), fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/RESUME_STATE.md")).unwrap());
        let line = format!("\"{{director}}/tools/{}\" {} \"{{project}}\"", exe("stand_in"), if how == "other" && platform == "agy" { "agy" } else { how });
        let hook = json!({"type": "command", "command": line, "timeout": 60});
        if platform == "dsh" {
            files.insert("adapters/deepseek/dsh_push_check.py".into(), b"import sys\nsys.exit(1 if 'refs/heads/' in sys.stdin.read() else 0)\n".to_vec());
        }
        let first = json!({
            "cld": {"file": ".claude/settings.local.json", "settings": {"env": {"A": "1"}, "hooks": {"PreToolUse": [{"matcher": "*", "hooks": [hook]}]}}},
            "cdx": {"file": ".codex/hooks.json", "settings": {"hooks": {"PreToolUse": [{"matcher": ".*", "hooks": [hook]}]}}},
            "agy": {"file": ".agents/hooks.json", "settings": {"dw": {"PreToolUse": [{"matcher": "*", "hooks": [hook]}]}}},
            // dw turns only the line of 6.2.0 into its own: the name of its push check has to stand in it
            "dsh": {"needs_git": true, "git": {"hook.dw-dsh-push.event": "pre-push", "hook.dw-dsh-push.command": "[ -z \"$DSH_SESSION_ID\" ] || python -I -X utf8 '{director}/adapters/deepseek/dsh_push_check.py' hook"}},
        });
        files.insert("tools/FIRST.json".into(), first.to_string().into());
        let mut list = format!("pack\t{platform}\t{version}\tcommit\n");
        for (name, bytes) in &files {
            fs::create_dir_all(pack.join(name).parent().unwrap()).unwrap();
            fs::write(pack.join(name), bytes).unwrap();
            list += &format!("{}\t{}\t{name}\n", bytes.len(), disk::sha(bytes));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(pack.join(name), fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        fs::write(pack.join("PACK"), format!("{list}{}\t-\tend\n", files.len())).unwrap();
        pack.to_string_lossy().into_owned()
    }
    /// Every file of the project but what DW keeps for itself (and the line that keeps that out of git), and the settings of git.
    fn snap(&self) -> BTreeMap<String, Vec<u8>> {
        fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in fs::read_dir(at).unwrap().flatten() {
                let name = e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                if matches!(name.as_str(), "DIRECTOR/dw" | "DIRECTOR/.gitignore" | ".git") {
                    continue;
                }
                if e.path().is_dir() { walk(root, &e.path(), out) } else { _ = out.insert(name, fs::read(e.path()).unwrap()) }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.root, &self.root, &mut out);
        // git writes an empty [section] line when the last key of it is gone: the keys count
        let keys = Command::new("git").arg("-C").arg(&self.root).args(["config", "--local", "--list"]).output().unwrap().stdout;
        out.insert("git config".into(), keys);
        out
    }
    fn uses(&self) -> String {
        fs::read_to_string(self.root.join("DIRECTOR/dw/current")).unwrap_or_default().lines().next().unwrap_or("").to_string()
    }
    fn place(&self) -> disk::Place {
        disk::place(&self.root, None).unwrap()
    }
    fn found(&self, skip: &str) -> Vec<&'static str> {
        let at = self.place();
        health::look(&health::Look { at: &at, platform: "cld", home: Some(self.base.join("home")), codex: None }, skip).into_iter().map(|f| f.0).collect()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// The last line says whether the protection is on; for Codex and Antigravity, that it is not known before the user has trusted it.
fn last_line(said: &str, platform: &str) -> bool {
    let last = said.trim_end().lines().last().unwrap_or("");
    if ["cdx", "agy"].contains(&platform) { last.starts_with("DW_INSTALL: WAIT_FOR_YOU") && last.contains("保護：還不確定") } else { last.starts_with("DW_INSTALL: OK") && last.contains("保護：開著") }
}

/// An empty folder without git: what must be stopped is stopped there as well, on every platform; and out again, with the records of the user left.
#[test]
fn an_empty_folder_without_git() {
    for platform in PLATFORMS {
        let mut lab = Lab::new(&format!("empty {platform}"));
        let root = lab.base.join("e");
        fs::create_dir_all(&root).unwrap();
        lab.root = root;
        if platform == "dsh" {
            lab.path = std::env::var_os("PATH").unwrap(); // its only check is Python still
        }
        let (pack, next) = (lab.pack(platform, "1.0", "other"), lab.pack(platform, "2.0", "other"));
        let said = lab.ok(&["install", "--pack", &pack]);
        assert!(last_line(&said, platform), "{platform}: {said}");
        let at = lab.place();
        assert_eq!(at.git.is_some(), platform == "dsh", "{platform}: git is made only where it is the only way");
        lab.talked();
        assert_eq!(lab.look(platform), [], "{platform}");
        // the reverse: without its hooks the same question is answered the other way
        lab.ok(&["install", "--undo"]);
        assert!(fs::read_dir(&lab.root).unwrap().flatten().all(|e| e.file_name() == "DIRECTOR" || !e.path().join("hooks.json").exists() && e.file_name() != ".git"), "{platform}");
        assert!(lab.look(platform).iter().any(|f| f.0 == "NOT_GUARDED"), "{platform}");
        // in once more, a new version, his words, and out for good
        lab.ok(&["install", "--pack", &pack]);
        lab.ok(&["install", "--pack", &next]);
        fs::write(lab.root.join("DIRECTOR/REQUESTS.md"), "his words\n").unwrap();
        lab.ok(&["remove", "--dry-run"]);
        assert_eq!(lab.uses(), "2.0");
        let said = lab.ok(&["remove"]);
        assert!(said.contains("REQUESTS.md") && said.trim_end().lines().last().unwrap().contains("保護：關了"), "{platform}: {said}");
        let left: Vec<String> = lab.snap().into_keys().filter(|k| k != "git config").collect();
        assert_eq!(left, ["DIRECTOR/REQUESTS.md"], "{platform}");
        assert!(!lab.root.join("DIRECTOR/dw").exists() && !lab.root.join(".git").exists(), "{platform}");
        assert_eq!(lab.care(&["remove"], 0).status.code(), Some(1), "{platform}: nothing is left to take out");
    }
}

/// LINK becomes a second name of FOLDER: what /var is to /private/var on a Mac, and a short name or a junction on Windows.
fn link(folder: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(folder, link).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        assert!(Command::new("cmd.exe").raw_arg(format!("/d /c mklink /J \"{}\" \"{}\"", link.display(), folder.display())).output().unwrap().status.success());
    }
}

/// One folder with two names, without git and with: what was put in under one name is known, kept, changed and taken out under the other.
#[test]
fn one_folder_with_two_names() {
    for (platform, git) in [("cld", false), ("cld", true), ("dsh", false), ("agy", false)] {
        let mut lab = Lab::new(&format!("names {platform} {git}"));
        if platform == "dsh" {
            lab.path = std::env::var_os("PATH").unwrap();
        }
        let (one, two) = (lab.pack(platform, "1.0", "other"), lab.pack(platform, "2.0", "other"));
        link(&lab.base, &lab.base.join("other name"));
        let names = [lab.base.join("other name/e"), lab.base.join("e")];
        fs::create_dir_all(&names[1]).unwrap();
        lab.root = names[1].clone();
        if git {
            lab.git(&["init", "-q"]);
        }
        let zero = lab.snap();
        for first in [0, 1] {
            let what = format!("{platform}, git {git}, first the {}", ["link", "folder"][first]);
            lab.root = names[first].clone();
            let said = lab.ok(&["install", "--pack", &one]);
            assert!(last_line(&said, platform), "{what}: {said}");
            lab.talked();
            lab.root = names[1 - first].clone();
            assert_eq!(lab.look(platform), [], "{what}");
            let file = lab.root.join("DIRECTOR/mine.txt");
            if git {
                lab.ok(&["install", "--hide", &file.to_string_lossy()]);
                lab.root = names[first].clone();
                let said = lab.ok(&["install", "--hide", &file.to_string_lossy()]);
                assert!(said.contains("DW_HIDE: DONE"), "{what}: {said}");
                lab.root = names[1 - first].clone();
            }
            lab.ok(&["install", "--pack", &two]);
            assert_eq!(lab.look(platform), [], "{what}: the new version");
            let wired = lab.snap();
            lab.root = names[first].clone();
            lab.ok(&["install", "--undo"]);
            assert!(lab.uses() == "1.0" && lab.snap() == wired, "{what}: the hooks are there once");
            let said = lab.ok(&["remove"]);
            assert!(!said.contains("拿掉 0 條"), "{what}: {said}");
            assert_eq!(lab.snap(), zero, "{what}");
        }
    }
}

/// The hooks of 6.x in every way the folder can be written: each is turned or taken out, none is left beside those of 7, and the way back gives the same bytes.
#[test]
fn six_in_every_way_it_can_be_written() {
    let program = exe("stand_in");
    let mut ways = vec!["DIRECTOR/tools", "./DIRECTOR/tools", "$CLAUDE_PROJECT_DIR/DIRECTOR/tools", "{root}/DIRECTOR/tools", "{root}/x/../DIRECTOR/tools", "{link}/p/DIRECTOR/tools"];
    if cfg!(windows) || cfg!(target_os = "macos") {
        ways.extend(["director/TOOLS", "{root}/director/tools"]);
    }
    if cfg!(windows) {
        ways.push("DIRECTOR\\tools");
    }
    for (n, way) in ways.into_iter().enumerate() {
        let lab = Lab::new(&format!("six {n}"));
        link(&lab.base, &lab.base.join("other name"));
        fs::create_dir_all(lab.root.join("DIRECTOR/tools")).unwrap();
        fs::create_dir_all(lab.root.join(".claude")).unwrap();
        fs::create_dir_all(lab.root.join("x")).unwrap();
        let root = lab.place().project;
        let folder = way.replace("{root}", &disk::flat(&root)).replace("{link}", &disk::flat(&lab.base.join("other name")));
        let old = json!({"type": "command", "command": format!("\"{folder}/{program}\" other \"{}\"", disk::flat(&root))});
        let his = json!({"type": "command", "command": "echo /somebody/DIRECTOR/tools/his.py"});
        let text = json!({"z": 1, "hooks": {"PreToolUse": [{"matcher": "*", "hooks": [old, his]}]}}).to_string();
        let files = [".claude/settings.local.json", ".claude/settings.json"].map(|f| lab.root.join(f));
        files.iter().for_each(|f| fs::write(f, &text).unwrap());
        #[cfg(unix)]
        files.iter().for_each(|f| fs::set_permissions(f, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap());
        // only he may read them: that stays so, and holds for every copy that is kept of them
        let secret = |when: &str| {
            #[cfg(unix)]
            for at in files.iter().cloned().chain(["install", "before"].map(|d| root.join("DIRECTOR/dw").join(d)).into_iter().filter(|d| d.exists())) {
                let mode = std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&at).unwrap().permissions());
                assert_eq!(mode & 0o077, 0, "{way}, {when}: {} {mode:o}", at.display());
            }
            let _ = when;
        };
        let zero = lab.snap();
        let count = |want: disk::Whose| {
            let mut all = [0, 0];
            for (n, f) in files.iter().enumerate() {
                disk::each(&disk::json(f).unwrap().unwrap(), "", &mut |_, h| all[n] += usize::from(disk::whose(h, &root.join("DIRECTOR")) == want));
            }
            all
        };
        assert_eq!((count(disk::Whose::Old), count(disk::Whose::Other)), ([1, 1], [1, 1]), "{way}");
        let pack = lab.pack("cld", "1.0", "other");
        let said = lab.ok(&["install", "--pack", &pack]);
        assert!(last_line(&said, "cld"), "{way}: {said}");
        assert_eq!((count(disk::Whose::Old), count(disk::Whose::Other)), ([0, 0], [1, 1]), "{way}: {said}");
        assert!(count(disk::Whose::Dw)[0] >= 1, "{way}");
        secret("7 is in");
        lab.ok(&["install", "--undo"]);
        assert!(lab.snap() == zero, "{way}: byte for byte");
        secret("back");
        lab.ok(&["install", "--pack", &pack]);
        lab.ok(&["remove"]);
        assert_eq!((count(disk::Whose::Old), count(disk::Whose::Dw), count(disk::Whose::Other)), ([0, 0], [0, 0], [1, 1]), "{way}");
        secret("removed");
    }
}

/// 6.x was there, 7 came, the settings were changed since: all hooks of both go, what is his stays, and the files of 6.x go by their own list.
#[test]
fn remove_takes_six_with_it() {
    let lab = Lab::new("six");
    let (file, tools) = (lab.root.join(".claude/settings.local.json"), lab.root.join("DIRECTOR/tools"));
    for dir in [file.parent().unwrap(), &tools.join("sub")] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(tools.join("sub/a.py"), "a").unwrap();
    fs::write(tools.join("b.py"), "changed").unwrap();
    fs::write(tools.join("INSTALL_MANIFEST.json"), json!({"files": [{"path": "sub/a.py", "sha256": disk::sha(b"a")}, {"path": "b.py", "sha256": disk::sha(b"b")}]}).to_string()).unwrap();
    let line = |s: &str| json!({"hooks": [{"type": "command", "command": s}]});
    let old = format!("python -I -X utf8 \"{}/DIRECTOR/tools/safe_hook_guard.py\"", disk::flat(&lab.place().project));
    fs::write(&file, json!({"model": "his", "hooks": {"PreToolUse": [line(&old)], "Stop": [line("echo mine")]}}).to_string()).unwrap();
    let said = lab.ok(&["remove"]);
    assert_eq!(serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap(), json!({"model": "his", "hooks": {"Stop": [line("echo mine")]}}), "{said}");
    assert!(!tools.join("sub").exists() && tools.join("b.py").exists() && !lab.root.join("DIRECTOR/dw").exists(), "{said}");
    // settings that cannot be read: a hook in there would lead nowhere, so the program stays
    let pack = lab.pack("cld", "1.0", "other");
    lab.ok(&["install", "--pack", &pack]);
    fs::write(&file, "{").unwrap();
    assert_eq!(lab.care(&["remove"], 0).status.code(), Some(1));
    assert!(lab.root.join("DIRECTOR/dw/current").is_file());
}

#[test]
fn there_and_back_without_python() {
    for platform in &PLATFORMS[..3] {
        let lab = Lab::new(platform);
        let file = lab.root.join(dw_care::install::settings_of(platform)[0]);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mine = b"{\"z\": 1, \"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"echo mine\"}]}]}}"; // his order, no line end
        fs::write(&file, mine).unwrap();
        let (zero, one, two) = (lab.snap(), lab.pack(platform, "1.0", "other"), lab.pack(platform, "2.0", "other"));
        let said = lab.ok(&["install", "--dry-run", "--pack", &one]);
        assert!(said.contains("DRY_RUN") && lab.snap() == zero && !lab.root.join("DIRECTOR").exists(), "{said}");
        let said = lab.ok(&["install", "--pack", &one]);
        assert!(said.contains("DW_HEALTH: OK") == (*platform == "cld") && last_line(&said, platform), "{platform}: {said}");
        let now: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(now["z"], 1);
        assert_eq!(now["hooks"]["Stop"][0]["hooks"][0]["command"], "echo mine");
        let in_use = lab.snap();
        lab.talked();
        lab.ok(&["install", "--pack", &one]);
        assert_eq!(lab.snap(), in_use, "the same version once more");
        lab.ok(&["install", "--pack", &two]);
        assert_eq!((lab.uses().as_str(), lab.snap() == in_use), ("2.0", true), "a new version leaves the settings as they are");
        assert!(lab.ok(&["health"]).contains("DW_HEALTH: OK"));
        lab.ok(&["install", "--undo"]);
        assert_eq!(lab.uses(), "1.0");
        lab.ok(&["install", "--undo"]);
        assert_eq!(lab.snap(), zero, "{platform}: byte for byte");
        assert_eq!(lab.care(&["install", "--undo"], 0).status.code(), Some(1));
        assert_eq!(fs::read_dir(lab.base.join("home")).unwrap().flatten().filter(|e| e.file_name() != "AppData").count(), 0, "the folder of the user is not touched");
    }
}

/// DeepSeek has only the check before a push, and the one there is is still Python: where none can be found the install says so and goes back.
#[test]
fn a_check_that_cannot_run_is_not_called_installed() {
    let lab = Lab::new("dsh");
    let (zero, pack) = (lab.snap(), lab.pack("dsh", "1.0", "other"));
    let done = lab.care(&["install", "--pack", &pack], 0);
    let said = String::from_utf8_lossy(&done.stderr).into_owned();
    assert_eq!(done.status.code(), Some(1), "{said}");
    assert!(said.contains("找不到 Python") && said.contains("設定已經還原"), "{said}");
    assert_eq!(lab.snap(), zero);
}

#[test]
fn a_check_that_stops_nothing_or_everything_is_taken_back() {
    for how in ["deaf", "strict"] {
        let lab = Lab::new(how);
        let (zero, pack) = (lab.snap(), lab.pack("cld", "1.0", how));
        let done = lab.care(&["install", "--pack", &pack], 0);
        assert_eq!(done.status.code(), Some(1), "{how}: {}", String::from_utf8_lossy(&done.stdout));
        assert_eq!(lab.snap(), zero, "{how}");
    }
}

/// A busy computer is no broken protection: asked once more with more time; and where that is not enough, what was put in stays, and the last line says it was not tried.
#[test]
fn too_busy_is_not_the_same_as_off() {
    for (ms, word) in [("4500", "DW_INSTALL: OK"), ("12000", "DW_INSTALL: NOT_TRIED")] {
        let lab = Lab::new(&format!("slow {ms}"));
        let said = lab.ok(&["install", "--pack", &lab.pack("cld", "1.0", &format!("slow{ms}"))]);
        assert!(said.trim_end().lines().last().unwrap().starts_with(word), "{ms}: {said}");
        assert_eq!(lab.uses(), "1.0");
        assert!(fs::read_to_string(lab.root.join(".claude/settings.local.json")).unwrap().contains("guard."));
    }
}

/// The new version is asked, not the one before; when it stops nothing, the one before is back.
#[test]
fn a_new_version_that_stops_nothing_is_taken_back() {
    let lab = Lab::new("new deaf");
    let (good, deaf) = (lab.pack("cld", "1.0", "other"), lab.pack("cld", "2.0", "deaf"));
    lab.ok(&["install", "--pack", &good]);
    let done = lab.care(&["install", "--pack", &deaf], 0);
    assert_eq!((done.status.code(), lab.uses().as_str()), (Some(1), "1.0"), "{}", String::from_utf8_lossy(&done.stdout));
    assert!(lab.ok(&["health"]).contains("DW_HEALTH: OK"));
}

/// Five versions later the folder holds the three one can come back to, and the one an open conversation uses.
#[test]
fn old_versions_do_not_pile_up() {
    let lab = Lab::new("pile");
    for n in 1..=5 {
        lab.ok(&["install", "--pack", &lab.pack("cld", &format!("{n}.0"), "other")]);
        if n == 1 {
            fs::create_dir_all(lab.root.join("DIRECTOR/dw/sessions")).unwrap();
            fs::write(lab.root.join("DIRECTOR/dw/sessions/open"), "1.0").unwrap();
        }
    }
    let mut left: Vec<String> = fs::read_dir(lab.root.join("DIRECTOR/dw/versions")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["1.0", "4.0", "5.0"]);
    lab.ok(&["install", "--undo"]);
    assert_eq!(lab.uses(), "4.0");
    assert!(lab.ok(&["health"]).contains("DW_HEALTH: OK"));
}

/// He has all hooks turned off: that is his to change. DW is in, and says it is not on.
#[test]
fn installed_is_not_the_same_as_on() {
    let lab = Lab::new("off");
    fs::create_dir_all(lab.root.join(".claude")).unwrap();
    fs::write(lab.root.join(".claude/settings.local.json"), "{\"disableAllHooks\": true}").unwrap();
    let done = lab.care(&["install", "--pack", &lab.pack("cld", "1.0", "other")], 0);
    let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    let last = said.trim_end().lines().last().unwrap();
    assert!(done.status.code() == Some(1) && last.starts_with("DW_INSTALL: NOT_ON") && last.contains("保護：沒有開"), "{said}");
}

/// Each way in which a platform does not call the checks, though they would stop: that is said, with what to press, and nobody is told it is on. And once it is on, that.
#[test]
fn not_on_is_never_called_on() {
    let last = |lab: &Lab, words: &[&str]| {
        let done = lab.care(words, 0);
        let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)).trim_end().to_string();
        (done.status.code() == Some(0), said.lines().last().unwrap_or("").to_string(), said)
    };
    let on = |lab: &Lab, what: &str| {
        let (fine, end, said) = last(lab, &["health"]);
        assert!(fine && end.contains("真的有在擋"), "{what}: {said}");
    };
    let not = |lab: &Lab, what: &str, end_has: &str, press: &str| {
        let (fine, end, said) = last(lab, &["health"]);
        assert!(!fine && end.contains(end_has) && !said.contains("真的有在擋") && said.contains(press), "{what}: {said}");
    };
    // Codex: asked itself
    let lab = Lab::new("trust");
    lab.codex("folder");
    let pack = lab.pack("cdx", "1.0", "other");
    let (_, end, said) = last(&lab, &["install", "--pack", &pack]);
    assert!(end.starts_with("DW_INSTALL: WAIT_FOR_YOU") && end.contains("保護：還沒開") && said.contains("/hooks") && !said.contains("真的有在擋"), "{said}");
    for (trust, press) in [("folder", "信不信任這個資料夾"), ("untrusted", "/hooks"), ("modified", "/hooks"), ("disabled", "/hooks")] {
        lab.codex(trust);
        lab.talked(); // that it was asked once proves nothing against what Codex says now
        not(&lab, trust, "還沒有在擋", press);
    }
    lab.codex("trusted");
    on(&lab, "trusted");
    assert!(last(&lab, &["install", "--pack", &pack]).1.starts_with("DW_INSTALL: OK"));
    lab.codex("junk");
    on(&lab, "Codex does not answer, but a conversation was checked");
    fs::remove_file(lab.root.join("DIRECTOR/dw/sessions/real")).unwrap();
    not(&lab, "Codex does not answer", "還不確定", "/hooks");
    // Antigravity: does not say, so only a conversation that was checked counts
    let lab = Lab::new("seen");
    lab.ok(&["install", "--pack", &lab.pack("agy", "1.0", "other")]);
    not(&lab, "agy", "還不確定", "選信任");
    lab.talked();
    on(&lab, "agy");
    let file = lab.root.join(".agents/hooks.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    data["dw"]["enabled"] = false.into();
    fs::write(&file, data.to_string()).unwrap();
    not(&lab, "agy, switched off", "還沒有在擋", "enabled");
    // DeepSeek: git says whether it runs the check
    let mut lab = Lab::new("pushed");
    lab.path = std::env::var_os("PATH").unwrap();
    lab.ok(&["install", "--pack", &lab.pack("dsh", "1.0", "other")]);
    on(&lab, "dsh");
    lab.git(&["config", "hook.dw-dsh-push.enabled", "false"]);
    not(&lab, "dsh, switched off", "還沒有在擋", "hook.dw-dsh-push.enabled");
    lab.git(&["config", "--unset", "hook.dw-dsh-push.enabled"]);
    // Claude Code: what an administrator has set goes first
    let file = lab.base.join("managed.json");
    for (text, off) in [("{\"allowManagedHooksOnly\": true}", true), ("{\"disableAllHooks\": true}", true), ("{\"allowManagedHooksOnly\": false, \"hooks\": {}}", false)] {
        fs::write(&file, text).unwrap();
        assert_eq!(dw_care::called::managed_says_no(&file).is_some(), off, "{text}");
    }
    assert!(dw_care::called::managed_says_no(&lab.base.join("none")).is_none());
}

/// A git that runs no hooks from its settings: a file calls the check, what the project had there runs first and still counts, and it comes back as it was.
#[test]
fn a_git_older_than_its_own_hooks() {
    let mut lab = Lab::new("old git");
    lab.path = std::env::var_os("PATH").unwrap();
    let old = |words: &[&str]| {
        let done = Command::new(CARE).args(words).arg("--project").arg(&lab.root).env("PATH", &lab.path).env("DW_CARE_OLD_GIT", "1").output().unwrap();
        (done.status.code(), format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
    };
    let (file, pack) = (lab.root.join(".git/hooks/pre-push"), lab.pack("dsh", "1.0", "other"));
    let push = |session: &str, name: &str| {
        let sh = if cfg!(windows) { PathBuf::from(String::from_utf8(Command::new("git").arg("--exec-path").output().unwrap().stdout).unwrap().trim()).ancestors().nth(3).unwrap().join("usr/bin/sh.exe") } else { "sh".into() };
        let mut c = Command::new(sh).arg(&file).args(["origin", name]).current_dir(&lab.root).env("DSH_SESSION_ID", session).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        std::io::Write::write_all(&mut c.stdin.take().unwrap(), b"refs/heads/main 1 refs/heads/main 2\n").unwrap();
        c.wait().unwrap().success()
    };
    for his in [None, Some("#!/bin/sh\nread line\n[ \"$2 $line\" != \"no refs/heads/main 1 refs/heads/main 2\" ]\n")] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        if let Some(text) = his {
            fs::write(&file, text).unwrap();
            #[cfg(unix)]
            fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        }
        let (code, said) = old(&["install", "--pack", &pack]);
        assert!(code == Some(0) && said.contains("DW_INSTALL: OK"), "{said}");
        assert!(!push("an AI", "yes") && push("", "yes"), "the AI is stopped, he himself is not");
        assert_eq!(push("", "no"), his.is_none(), "what the project had there still counts");
        let ours = fs::read(&file).unwrap();
        fs::write(&file, "#!/bin/sh\n").unwrap(); // somebody put another one there
        assert!(old(&["health"]).1.contains("沒有在擋"));
        fs::write(&file, ours).unwrap();
        assert!(old(&["health"]).1.contains("真的有在擋"));
        assert_eq!(old(&["remove"]).0, Some(0));
        assert_eq!(fs::read_to_string(&file).ok().as_deref(), his, "as it was");
        #[cfg(unix)]
        assert!(his.is_none() || std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&file).unwrap().permissions()) & 0o777 == 0o700);
        assert!(!file.with_file_name("pre-push.before-dw").exists());
    }
    // the project keeps its hooks elsewhere: that is its own, and it is said that nothing is stopped
    lab.git(&["config", "core.hooksPath", "githooks"]);
    let (code, said) = old(&["install", "--pack", &pack]);
    assert!(code == Some(1) && said.contains("core.hooksPath") && !lab.root.join("githooks").exists(), "{said}");
}

/// The list of the old words (data/old.tsv): each new word it names is there.
#[test]
fn where_the_old_words_went() {
    let mut rows = 0;
    for row in include_str!("../data/old.tsv").lines().filter(|l| !l.starts_with('#')) {
        let part: Vec<&str> = row.split('\t').collect();
        assert!(part.len() >= 3 && !part[2].is_empty(), "{row}");
        assert!(part[2] != "GONE" || part.get(3).is_some_and(|why| !why.is_empty()), "gone, and no reason: {row}");
        let mut words = part[2].split(' ');
        if let (Some("dw"), Some(name)) = (words.next(), words.next()) && let Some(known) = dw_care::COMMANDS.iter().find(|c| c.0 == name) {
            words.filter(|w| w.starts_with("--")).for_each(|w| assert!(known.2.contains(&w), "{w}: {row}"));
        }
        rows += 1;
    }
    assert!(rows > 100);
    assert!(!include_str!("../data/old.tsv").contains("\tNEXT"), "every old word has come to an end");
}

#[test]
fn a_pack_that_is_not_whole_is_not_installed() {
    let lab = Lab::new("pack");
    let zero = lab.snap();
    type Change = fn(&Path);
    let broken: [(&str, Change); 8] = [
        ("one byte", |p| fs::write(p.join("tools/EDITION.json"), "{}").unwrap()),
        ("one more", |p| fs::write(p.join("tools/more.py"), "").unwrap()),
        ("its program came down half", |p| {
            let b = fs::read(p.join(exe("dw"))).unwrap();
            fs::write(p.join(exe("dw")), &b[..b.len() / 2]).unwrap();
        }),
        ("its program is empty", |p| fs::write(p.join(exe("dw")), "").unwrap()),
        ("one less", |p| fs::remove_file(p.join("tools/templates/BRIEF.md")).unwrap()),
        ("cut off", |p| {
            let t = fs::read_to_string(p.join("PACK")).unwrap();
            fs::write(p.join("PACK"), t.lines().take(4).collect::<Vec<_>>().join("\n")).unwrap();
        }),
        ("only its last line is gone", |p| {
            let t = fs::read_to_string(p.join("PACK")).unwrap();
            fs::write(p.join("PACK"), t.lines().filter(|l| !l.ends_with("\tend")).map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        }),
        ("no list", |p| fs::remove_file(p.join("PACK")).unwrap()),
    ];
    for (n, (what, change)) in broken.iter().enumerate() {
        let pack = lab.pack("cld", &format!("1.{n}"), "other");
        change(Path::new(&pack));
        assert_eq!(lab.care(&["install", "--pack", &pack], 0).status.code(), Some(1), "{what}");
        assert!(lab.snap() == zero && !lab.root.join("DIRECTOR").exists(), "{what}");
    }
}

/// Nobody may start this file: as a computer that lets only signed programs run.
fn forbid(file: &Path) {
    if cfg!(windows) {
        assert!(Command::new("icacls").arg(file).args(["/deny", "*S-1-1-0:(X)"]).output().unwrap().status.success());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(file, fs::Permissions::from_mode(0o644)).unwrap();
    }
}

/// The program of the pack does not start here: refused, empty, cut off. (Half of it is no question on Linux: what is loaded stands in the first half, so it still starts and
/// still stops what it must. A download that came half is stopped by the list of the pack and by the hash in the line of the page, whether it starts or not.) Nothing is changed, it is said in plain words, and there is a way that works.
#[test]
fn a_program_that_does_not_start_changes_nothing() {
    let whole = fs::read(built(&exe("dw"))).unwrap();
    let other = fs::read(built(&format!("examples/{}", exe("stand_in")))).unwrap(); // it runs, and is not dw
    for (n, what) in ["refused", "empty", "torn", "another"].into_iter().enumerate() {
        let lab = Lab::new(what);
        let good = lab.pack("cld", "1.0", "other");
        let bytes = match what { "empty" => &[][..], "torn" => &whole[..65536], "another" => &other[..], _ => &whole[..] };
        let bad = lab.pack_of("cld", &format!("2.{n}"), "other", bytes);
        if what == "refused" {
            forbid(&Path::new(&bad).join(exe("dw")));
        }
        let zero = lab.snap();
        let refused = |way: &str| {
            let done = lab.care(&["install", "--pack", &bad], 0);
            let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
            assert_eq!(done.status.code(), Some(1), "{what}: {said}");
            assert!(said.contains("什麼都沒有改") && said.contains(way), "{what}: {said}");
        };
        refused("改裝 6.2.x");
        assert!(lab.snap() == zero && !lab.root.join("DIRECTOR").exists(), "{what}");
        // wired as 6.2.0 does it
        let file = lab.root.join(".claude/settings.local.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let line = format!("python -I -X utf8 \"{}/DIRECTOR/tools/safe_hook_guard.py\"", disk::flat(&lab.place().project));
        fs::write(&file, json!({"hooks": {"PreToolUse": [{"hooks": [{"type": "command", "command": line}]}]}}).to_string()).unwrap();
        let six = lab.snap();
        refused("留在現在的 6.2.0");
        assert!(lab.snap() == six && !lab.root.join("DIRECTOR").exists(), "{what}");
        fs::remove_file(&file).unwrap();
        // and a project that has a version which works
        lab.ok(&["install", "--pack", &good]);
        let (had, uses) = (lab.snap(), lab.uses());
        refused("留在現在的 1.0");
        assert!(lab.snap() == had && lab.uses() == uses, "{what}");
        assert!(lab.ok(&["health"]).contains("DW_HEALTH: OK"), "{what}");
    }
}

#[test]
fn who_refused_it() {
    for (code, windows, word) in [(4551, true, "智慧型應用程式控制"), (1260, true, "管理規則"), (225, true, "防毒"), (5, true, "權限"), (193, true, "沒有下載完"), (216, true, "別的系統"), (13, false, "權限"), (8, false, "沒有下載完")] {
        let said = dw_care::install::refused(Some(code), windows).unwrap_or("");
        assert!(said.contains(word) && !said.contains('關'), "{code}: {said}");
    }
    assert_eq!(dw_care::install::refused(Some(4551), false), None);
    assert_eq!(dw_care::install::refused(None, true), None);
}

/// Ended before its first change, its second, ..: the same line once more, or --undo, puts it right.
#[test]
fn cut_off_anywhere() {
    let lab = Lab::new("cut");
    fs::create_dir_all(lab.root.join(".claude")).unwrap();
    fs::write(lab.root.join(".claude/settings.local.json"), "{\"z\":1}").unwrap();
    let (zero, pack) = (lab.snap(), lab.pack("cld", "1.0", "other"));
    let mut cut = 0;
    for n in 1..200 {
        let code = lab.care(&["install", "--pack", &pack], n).status.code();
        if code == Some(0) {
            break;
        }
        assert_eq!(code, Some(77));
        cut = n;
        if n % 2 == 0 && lab.root.join("DIRECTOR/dw/install").is_dir() {
            let undone = lab.care(&["install", "--undo"], 0);
            assert!(undone.status.success() || String::from_utf8_lossy(&undone.stderr).contains("沒有東西可以退"), "{n}: {}", String::from_utf8_lossy(&undone.stderr));
        } else {
            lab.ok(&["install", "--pack", &pack]);
            lab.ok(&["install", "--undo"]);
        }
        assert_eq!(lab.snap(), zero, "cut off at {n}");
    }
    assert!(cut > 20, "only {cut} changes");
}

/// What the user changed after the install stays; only our hooks go.
#[test]
fn what_was_changed_since_stays() {
    let lab = Lab::new("since");
    let pack = lab.pack("cld", "1.0", "other");
    lab.ok(&["install", "--pack", &pack]);
    let file = lab.root.join(".claude/settings.local.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    data["model"] = "his".into();
    fs::write(&file, data.to_string()).unwrap();
    fs::write(lab.root.join("DIRECTOR/BRIEF.md"), "his words\n").unwrap();
    lab.ok(&["install", "--undo"]);
    let data: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!((data["model"].as_str(), data["hooks"].to_string().contains("guard.")), (Some("his"), false), "{data}");
    assert_eq!(fs::read_to_string(lab.root.join("DIRECTOR/BRIEF.md")).unwrap(), "his words\n");
}

#[test]
fn every_working_folder_is_wired() {
    let lab = Lab::new("trees");
    let pack = lab.pack("cld", "1.0", "other");
    lab.git(&["worktree", "add", "-q", "../w1", "-b", "w1"]);
    lab.ok(&["install", "--pack", &pack]);
    let file = lab.base.join("w1/.claude/settings.local.json");
    assert!(fs::read_to_string(&file).unwrap().contains("guard."));
    assert!(fs::read_to_string(lab.root.join("DIRECTOR/dw/repair.txt")).unwrap().trim_end().ends_with("/p\""), "the repair line names the project itself");
    lab.git(&["worktree", "add", "-q", "../w2", "-b", "w2"]);
    assert_eq!(lab.found(""), ["TREE_WITHOUT"]);
    assert_eq!(lab.found("TREE_WITHOUT"), [""; 0]);
    lab.ok(&["install", "--pack", &pack]);
    assert_eq!(lab.found(""), [""; 0]);
}

/// Each thing health looks at: broken once it is said; taken out of the list nobody says it. So each of them is needed.
#[test]
fn each_thing_health_looks_at() {
    let lab = Lab::new("health");
    let pack = lab.pack("cld", "1.0", "other");
    lab.ok(&["install", "--pack", &pack]);
    assert_eq!(lab.found(""), [""; 0]);
    let settings = lab.root.join(".claude/settings.local.json");
    let whole = fs::read(&settings).unwrap();
    let with = |change: &dyn Fn(&mut Value)| {
        let mut data: Value = serde_json::from_slice(&whole).unwrap();
        change(&mut data);
        fs::write(&settings, data.to_string()).unwrap();
    };
    let both = |code: &str| {
        assert!(lab.found("").contains(&code), "{code} is not said: {:?}", lab.found(""));
        assert!(!lab.found(code).contains(&code), "{code}: something else says it as well");
    };
    with(&|d| d["disableAllHooks"] = true.into());
    both("HOOKS_OFF");
    fs::write(&settings, "{").unwrap();
    both("SETTINGS_BROKEN");
    with(&|d| d["hooks"]["PreToolUse"] = json!([]));
    both("NOT_GUARDED");
    let book = lab.root.join("DIRECTOR/dw/checks-cld.json");
    let list = fs::read(&book).unwrap();
    let mut more: Value = serde_json::from_slice(&list).unwrap();
    more["Stop-1"] = more["PreToolUse-1"].clone();
    for at in [&book, &lab.root.join("DIRECTOR/dw/spare/checks-cld.json")] {
        fs::write(at, more.to_string()).unwrap();
    }
    fs::write(&settings, &whole).unwrap();
    both("SOME_GONE");
    for at in [&book, &lab.root.join("DIRECTOR/dw/spare/checks-cld.json")] {
        fs::write(at, &list).unwrap();
    }
    with(&|d| d["hooks"]["Stop"] = json!([{"hooks": [{"type": "command", "command": "python gone/x.py"}]}]));
    both("SCRIPT_GONE");
    fs::write(&settings, &whole).unwrap();
    let undo = lab.root.join("DIRECTOR/dw/install/0001/undo.json");
    let done = fs::read_to_string(&undo).unwrap();
    fs::write(&undo, done.replace("\"done\"", "\"begun\"")).unwrap();
    both("CUT_OFF");
    fs::write(&undo, done).unwrap();
    for name in [".git/info/exclude", "DIRECTOR/.gitignore"] {
        fs::write(lab.root.join(name), "").unwrap();
    }
    both("IN_GIT");
    lab.ok(&["install", "--pack", &pack]);
    assert_eq!(lab.found(""), [""; 0], "the same line once more puts it right");
    for at in [lab.root.join("DIRECTOR/dw/versions/1.0"), PathBuf::from(&pack)] {
        fs::write(at.join("tools/EDITION.json"), "other").unwrap(); // and no good one is left anywhere
    }
    both("DW_BROKEN");
}

/// What health tells beside the protection: each one is said, and by nothing else.
#[test]
fn what_else_health_tells() {
    use dw_care::more;
    let lab = Lab::new("more");
    lab.ok(&["install", "--pack", &lab.pack("cld", "1.0", "other")]);
    let director = lab.root.join("DIRECTOR");
    let at = |skip: &str| more::look(&lab.place(), skip).0.into_iter().map(|f| f.0).collect::<Vec<_>>();
    let both = |code: &str| {
        assert_eq!(at(""), [code]);
        assert_eq!(at(code), [""; 0], "{code}: something else says it as well");
        let said = lab.care(&["health"], 0);
        assert!(said.status.code() == Some(1) && !String::from_utf8_lossy(&said.stdout).contains("還沒"), "{code}");
    };
    let resume = director.join("RESUME_STATE.md");
    let good = "PROGRESS: a\nDOING: b\nNEXT_STEP: c\nCOMMS: d\n";
    fs::write(&resume, good).unwrap();
    assert_eq!(at(""), [""; 0]);
    fs::write(&resume, "PROGRESS: a\nNEXT_STEP: c\nDOING: b\nCOMMS: d\n").unwrap();
    both("NO_HEADER");
    fs::write(&resume, format!("{good}\n{}", "x\n".repeat(11_000))).unwrap();
    both("TOO_LONG");
    fs::write(&resume, format!("{good}\n{}\n", "x".repeat(5000))).unwrap();
    both("TOO_LONG");
    fs::write(&resume, good).unwrap();
    fs::write(lab.root.join("CLAUDE.md"), "rule\n".repeat(201)).unwrap();
    both("TOO_LONG");
    fs::write(lab.root.join("CLAUDE.md"), format!("{}\n", "r".repeat(25_000))).unwrap();
    both("TOO_LONG");
    fs::remove_file(lab.root.join("CLAUDE.md")).unwrap();
    let config = director.join("director_work.json");
    for wrong in ["{\"window\": 5}", "{\"resume\": {\"max_bytes\": 0}}", "[1]"] {
        fs::write(&config, wrong).unwrap();
        both("CONFIG_WRONG");
    }
    fs::write(&config, "{").unwrap();
    assert_eq!(at(""), ["CONFIG_BROKEN"]);
    for (day, told) in [("2026-12-01", true), ("2099-01-01", false)] {
        fs::write(&config, format!("{{\"licenses\": [{{\"tool\": \"x\", \"expires\": \"{day}\"}}]}}")).unwrap();
        if told { both("RUNS_OUT") } else { assert_eq!(at(""), [""; 0]) }
    }
    let own = director.join("tools/local_checks");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("_part.py"), "").unwrap();
    assert!(more::look(&lab.place(), "").1.is_empty());
    fs::write(own.join("orders.py"), "").unwrap();
    assert!(more::look(&lab.place(), "").1.concat().contains("：orders.py）") && more::look(&lab.place(), "OWN_CHECKS").1.is_empty(), "a check of his that nobody runs is told");
    fs::remove_dir_all(&own).unwrap();
    fs::write(&config, "{\"licenses\": [{\"tool\": \"x\", \"expires\": \"soon\"}]}").unwrap();
    assert!(more::look(&lab.place(), "").1.len() == 1 && String::from_utf8_lossy(&lab.care(&["health"], 0).stdout).contains("沒有查到"), "what could not be read is told");
    fs::write(&config, "{}").unwrap();
    // two branches that change one line; a third that goes together with both
    let commit = |folder: &Path, file: &str, text: &str| {
        fs::write(folder.join(file), text).unwrap();
        for words in [&["add", file][..], &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "b"]] {
            assert!(Command::new("git").arg("-C").arg(folder).args(words).output().unwrap().status.success());
        }
    };
    for name in ["one", "two", "three"] {
        lab.git(&["worktree", "add", "-q", "-b", name, &lab.base.join(name).display().to_string()]);
    }
    commit(&lab.base.join("three"), "c.txt", "3\n");
    commit(&lab.base.join("one"), "a.txt", "one\n");
    assert_eq!(at(""), [""; 0]);
    commit(&lab.base.join("two"), "a.txt", "two\n");
    let objects = || Command::new("git").arg("-C").arg(&lab.root).args(["count-objects"]).output().unwrap().stdout;
    let before = objects();
    assert_eq!(more::clashes(&lab.place()).unwrap(), [("two".to_string(), "one".to_string(), vec!["a.txt".to_string()])]);
    assert_eq!(objects(), before, "nothing is left in the store of the project");
    assert!(at("") == ["CLASH"] && at("CLASH").is_empty());
}

#[test]
fn a_newer_version_is_seen_when_asked() {
    let lab = Lab::new("latest");
    lab.ok(&["install", "--pack", &lab.pack("cld", "1.0.0", "other")]);
    let page = lab.base.join("page");
    lab.git(&["clone", "-q", "--bare", ".", &page.display().to_string()]);
    let tag = |name: &str| assert!(Command::new("git").arg("-C").arg(&page).args(["tag", name]).output().unwrap().status.success());
    let edition = lab.root.join("DIRECTOR/dw/versions/1.0.0/tools/EDITION.json");
    fs::write(&edition, json!({"repo": disk::flat(&page)}).to_string()).unwrap();
    assert!(lab.ok(&["health", "--latest"]).contains("還沒有發過"));
    tag("v1.0.0+cld.3");
    tag("v2.0.0-rc.1");
    assert!(lab.ok(&["health", "--latest"]).contains("就是最新的"), "one to try first is no new version");
    tag("v1.0.10");
    tag("v1.0.9");
    assert!(lab.ok(&["health", "--latest"]).contains("新的版本 1.0.10"));
    let (now, then) = (lab.root.join("DIRECTOR/dw/current"), lab.root.join("DIRECTOR/dw/versions/1.0.10-rc.2+cld/tools"));
    fs::create_dir_all(&then).unwrap();
    fs::copy(&edition, then.join("EDITION.json")).unwrap();
    let was = fs::read(&now).unwrap();
    fs::write(&now, "1.0.10-rc.2+cld\n").unwrap();
    assert!(dw_care::more::latest(&lab.place()).unwrap().contains("新的版本 1.0.10"), "who has the one to try is told of the real one");
    fs::write(&now, was).unwrap();
    fs::write(&edition, json!({"repo": disk::flat(&lab.base.join("nowhere"))}).to_string()).unwrap();
    assert_eq!(lab.care(&["health", "--latest"], 0).status.code(), Some(1), "not reached is not up to date");
}

/// The old parts go, the file put together again is the old one, and who is cut off at any write has everything at least once.
#[test]
fn tidy_moves_word_for_word() {
    let lab = Lab::new("tidy");
    let director = lab.root.join("DIRECTOR");
    fs::create_dir_all(&director).unwrap();
    let file = director.join("RESUME_STATE.md");
    let rows: String = (10..28).map(|d| format!("- [x] 2026-12-{d} part {d}\n")).collect();
    let text = format!("PROGRESS: a\nDOING: b\nNEXT_STEP: c\nCOMMS: d\n\n## Log\n{rows}- 2026-11-01 not said to be done\n");
    fs::write(&file, &text).unwrap();
    let said = lab.ok(&["tidy"]);
    assert!(said.contains("8 段可以搬") && said.contains("--done 25-25") && fs::read_to_string(&file).unwrap() == text, "{said}");
    let history = || fs::read_dir(&director).unwrap().flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("RESUME_HISTORY_"));
    for stop in [1, 2, 1, 2] { // the copy, the history; then, the copy being there, the history and the file itself
        assert_eq!(lab.care(&["tidy", "--write"], stop).status.code(), Some(77));
        assert_eq!(fs::read_to_string(&file).unwrap(), text, "cut off at {stop}");
    }
    if let Some(h) = history() {
        fs::remove_file(h).unwrap();
    }
    lab.ok(&["tidy", "--write", "--done", "25"]);
    let (new, old) = (fs::read_to_string(&file).unwrap(), fs::read_to_string(history().unwrap()).unwrap());
    assert!(!new.contains("\n- [x] 2026-12-10") && new.contains("\n- [x] 2026-12-18") && old.contains("- [x] 2026-12-10 part 10\n") && old.contains("- 2026-11-01 not said to be done\n"));
    let mut back = new.clone();
    for part in old.split("<!-- RESUME_ARCHIVE ").skip(1) {
        let body = part.split_once("-->\n").unwrap().1.split_once("<!-- /RESUME_ARCHIVE -->").unwrap().0;
        let index = new.lines().find(|l| l.ends_with(&format!("sha256={}", &disk::sha(body.as_bytes())[..16]))).unwrap();
        back = back.replacen(&format!("{index}\n"), body, 1);
    }
    assert_eq!(back, text);
    assert!(fs::read_dir(&director).unwrap().flatten().any(|e| fs::read_to_string(e.path()).is_ok_and(|t| t == text)), "the file as it was lies beside it");
    assert!(lab.ok(&["tidy", "--write"]).contains("沒有可以搬的"));
    assert!(dw_care::tidy::swap(&file, b"what it was once", b"x").is_err() && fs::read_to_string(&file).unwrap() == new, "what somebody wrote meanwhile stays");
    for wrong in [&["tidy", "--keep", "0"][..], &["tidy", "--done", "x"], &["tidy", "--file", "none.md"]] {
        assert_eq!(lab.care(wrong, 0).status.code(), Some(1), "{wrong:?}");
    }
}

#[test]
fn a_time_to_wake_is_written_down() {
    let lab = Lab::new("wake");
    let director = lab.root.join("DIRECTOR");
    fs::create_dir_all(&director).unwrap();
    let file = director.join("RESUME_STATE.md");
    fs::write(&file, "PROGRESS: a\r\n- WAKE_AT: 2026-01-01T00:00:00Z window=5h\r\nWAKE_AT: 2026-01-01T00:00:00Z window=week\r\nlast\r\n").unwrap();
    assert!(lab.ok(&["wake"]).contains("2 個時間"));
    let said = lab.ok(&["wake", "--window", "5h", "--reset", "Your limit resets at 2099-01-01T05:00:00Z."]);
    let now = fs::read_to_string(&file).unwrap();
    assert!(now.starts_with("PROGRESS: a\r\nWAKE_AT: 2026-01-01T00:00:00Z window=week\r\nlast\r\nRESET_AT: 2099-01-01T05:00:00Z window=5h local=") && now.contains("\r\nWAKE_AT: 2099-01-01T05:02:00Z window=5h local="), "{now}");
    assert!(said.contains("程式關掉就不會自己回來"), "nobody may think that this wakes anything by itself");
    fs::write(director.join("director_work.json"), "{\"runtime\": {\"stop_gate\": {\"wake_margin_min\": 5, \"wake_file\": \"WAKE.md\"}}}").unwrap();
    lab.ok(&["wake", "--window", "5h", "--reset", "2099-01-01T05:00:00Z"]);
    assert!(fs::read_to_string(director.join("WAKE.md")).unwrap().contains("WAKE_AT: 2099-01-01T05:05:00Z"));
    lab.ok(&["wake", "--window", "5h", "--reset", "2099-01-01T05:00:00Z", "--margin", "1"]);
    assert!(fs::read_to_string(director.join("WAKE.md")).unwrap().contains("WAKE_AT: 2099-01-01T05:01:00Z"));
    assert!(lab.ok(&["wake", "--window", "5h", "--reset", "UNKNOWN"]).contains("poll=30m"));
    lab.ok(&["wake", "--window", "5h", "--off"]);
    assert_eq!(fs::read_to_string(director.join("WAKE.md")).unwrap(), "");
    for wrong in [&["--at", "2020-01-01T00:00Z"][..], &["--at", "soon"], &["--reset", "0", "--margin", "61"], &["--reset", "1", "--at", "2"], &[]] {
        assert_eq!(lab.care(&[&["wake", "--window", "5h"], wrong].concat(), 0).status.code(), Some(1), "{wrong:?}");
    }
    assert_eq!(lab.care(&["wake", "--off"], 0).status.code(), Some(1));
}

/// "window", "plugins_off" and "agents" of director_work.json, and the two helper files: what the user has himself stays, and a way back takes them out.
#[test]
fn what_the_project_wants() {
    let lab = Lab::new("wants");
    let pack = PathBuf::from(lab.pack("cld", "1.0", "other"));
    let add = |name: &str, text: &str| {
        fs::create_dir_all(pack.join(name).parent().unwrap()).unwrap();
        fs::write(pack.join(name), text).unwrap();
    };
    let mut first: Value = serde_json::from_slice(&fs::read(pack.join("tools/FIRST.json")).unwrap()).unwrap();
    first["cld"]["beside"] = json!({".claude/agents/r.md": "tools/templates/agents/r.md", ".claude/agents/w.md": "tools/templates/agents/w.md"});
    add("tools/FIRST.json", &first.to_string());
    add("tools/templates/agents/r.md", "r");
    add("tools/templates/agents/w.md", "w");
    let old = fs::read_to_string(pack.join("PACK")).unwrap();
    let head = old.lines().next().unwrap().to_string();
    let mut names = Vec::new();
    for entry in old.lines().skip(1).filter_map(|l| l.split('\t').nth(2)).filter(|n| *n != "end").chain(["tools/templates/agents/r.md", "tools/templates/agents/w.md"]) {
        let bytes = fs::read(pack.join(entry)).unwrap();
        names.push(format!("{}\t{}\t{entry}", bytes.len(), disk::sha(&bytes)));
    }
    add("PACK", &format!("{head}\n{}\n{}\t-\tend\n", names.join("\n"), names.len()));
    let pack = pack.display().to_string();
    fs::create_dir_all(lab.root.join("DIRECTOR")).unwrap();
    fs::create_dir_all(lab.root.join(".claude/agents")).unwrap();
    fs::write(lab.root.join(".claude/agents/w.md"), "his own").unwrap();
    let config = lab.root.join("DIRECTOR/director_work.json");
    fs::write(&config, "{\"window\": 5}").unwrap();
    assert_eq!(lab.care(&["install", "--pack", &pack], 0).status.code(), Some(1));
    fs::write(&config, "{\"window\": 300000, \"plugins_off\": [\"a@b\", \"example-plugin@x\"]}").unwrap();
    let zero = lab.snap();
    lab.ok(&["install", "--pack", &pack]);
    let set: Value = serde_json::from_slice(&fs::read(lab.root.join(".claude/settings.local.json")).unwrap()).unwrap();
    assert_eq!((&set["autoCompactWindow"], &set["env"]["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], &set["enabledPlugins"], &set["env"]["A"]), (&json!(300_000), &json!("300000"), &json!({"a@b": false}), &json!("1")));
    let text = |n: &str| fs::read_to_string(lab.root.join(n)).unwrap_or_default();
    assert_eq!((text(".claude/agents/r.md"), text(".claude/agents/w.md")), ("r".to_string(), "his own".to_string()));
    let seen = Command::new("git").arg("-C").arg(&lab.root).args(["status", "--porcelain", "-uall"]).output().unwrap().stdout;
    assert!(!String::from_utf8_lossy(&seen).contains("r.md"), "git does not see it");
    lab.ok(&["install", "--undo"]);
    assert_eq!(lab.snap().get(".claude/agents/r.md"), None);
    assert_eq!(lab.snap().get(".claude/agents/w.md"), zero.get(".claude/agents/w.md"));
    fs::write(&config, "{\"agents\": false}").unwrap();
    lab.ok(&["install", "--pack", &pack]);
    assert_eq!(text(".claude/agents/r.md"), "");
}
