//! dw install: the first time, and every new version. Says what it is going to change, does it, looks whether it works, and goes back by itself when it does not.
//! It writes into the project only, never into the settings of the user (they hold for every project: that step is the user's own).
//! The version itself is put in by `dw switch` of the version that comes (store.rs of dw); here is what stands around it.
use crate::disk::{Place, Whose, each, flat, git, git_ok, json, place, private, put, read, same, sha, step, turns, whose, why, written};
use crate::{Words, health, hide};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PROGRAM: &str = if cfg!(windows) { "dw.exe" } else { "dw" };

/// What a project that has none of it gets, in DIRECTOR/. A name that is there already is left as it is.
enum From {
    Pack(&'static str),
    Text(&'static str),
}
/// After a way back: what is as it was, and what is not.
const KEPT: &str = "設定已經還原；下載的程式留在 DIRECTOR/dw，下次不用重新下載";
/// The tokens a conversation can be given before it is summed up.
pub const WINDOW: std::ops::RangeInclusive<u64> = 100_000..=1_000_000;

const START: [(&str, From); 9] = [
    ("director_work.json", From::Text("{\n  \"schema_version\": 1,\n  \"mode\": \"general\"\n}\n")),
    ("DIRECTOR_LOG.md", From::Text("# DIRECTOR_LOG\n")),
    ("RESUME_STATE.md", From::Pack("tools/templates/RESUME_STATE.md")),
    ("BRIEF.md", From::Pack("tools/templates/BRIEF.md")),
    ("REQUESTS.md", From::Pack("tools/templates/REQUESTS.md")),
    ("DECISION_REGISTER.md", From::Pack("tools/templates/DECISION_REGISTER.md")),
    ("PO_PENDING.md", From::Pack("tools/templates/PO_PENDING.md")),
    ("KNOWN_ISSUES.md", From::Text(include_str!("../data/KNOWN_ISSUES.md"))),
    ("ANTI_REPEAT_INDEX.md", From::Text(include_str!("../data/ANTI_REPEAT_INDEX.md"))),
];

// ---- the pack ----

pub struct Pack {
    pub root: PathBuf,
    pub platform: String,
    pub version: String,
}

/// Reads PACK, the list the release was made with, and every file it names. One byte off, one file more or less: nothing is installed.
pub fn pack(root: &Path) -> Result<Pack, String> {
    let root = std::path::absolute(root).map_err(|e| why(root, e))?;
    let text = read(&root.join("PACK"))?.ok_or_else(|| format!("{} 裡沒有 PACK，不是 DW 的包；給解開後的資料夾：--pack 資料夾", root.display()))?;
    let text = String::from_utf8_lossy(&text).into_owned();
    let mut lines = text.lines();
    let mut head = lines.next().unwrap_or("").split('\t');
    let (Some("pack"), Some(_), Some(version)) = (head.next(), head.next(), head.next()) else { return Err("PACK 第一行讀不懂：重新下載".into()) };
    let (mut listed, mut end) = (BTreeMap::new(), None);
    for line in lines {
        let mut part = line.splitn(3, '\t');
        match (part.next(), part.next(), part.next()) {
            (Some(n), Some("-"), Some("end")) => end = n.parse::<usize>().ok(),
            (Some(_), Some(sha), Some(name)) => _ = listed.insert(name.to_string(), sha.to_string()),
            _ => return Err("PACK 有一行讀不懂：重新下載".into()),
        }
    }
    if end != Some(listed.len()) {
        return Err("PACK 沒有寫完：重新下載".into());
    }
    let mut bad: Vec<String> = Vec::new();
    for (name, want) in &listed {
        if read(&root.join(name))?.map(|b| sha(&b)).as_ref() != Some(want) {
            bad.push(name.clone());
        }
    }
    for part in ["tools", "adapters"] {
        below(&root, part, &mut |name| if !listed.contains_key(&name) { bad.push(format!("{name}（多出來的）")) })?;
    }
    if !bad.is_empty() {
        return Err(format!("這個包有 {} 個檔和清單不一樣（{}），沒有安裝：重新下載", bad.len(), bad.iter().take(3).cloned().collect::<Vec<_>>().join("、")));
    }
    if !listed.contains_key(PROGRAM) {
        return Err(format!("這個包沒有 {PROGRAM}：下載的是別的系統的包"));
    }
    let edition = json(&root.join("tools/EDITION.json"))?.unwrap_or_default();
    let platform = edition.get("platform").and_then(Value::as_str).unwrap_or("").to_string();
    Ok(Pack { root, platform, version: version.into() })
}

fn below(root: &Path, folder: &str, f: &mut dyn FnMut(String)) -> Result<(), String> {
    let at = root.join(folder);
    if !at.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(&at).map_err(|e| why(&at, e))?.flatten() {
        let name = format!("{folder}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() { below(root, &name, f)? } else { f(name) }
    }
    Ok(())
}

/// Does the program of the pack start at all on this computer? Asked before anything is changed: where it is refused, no later step can help.
fn starts(pack: &Pack) -> Result<(), String> {
    let exe = pack.root.join(PROGRAM);
    let ran = Command::new(&exe).arg("version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().and_then(|mut child| {
        for _ in 0..600 {
            if child.try_wait()?.is_some() {
                return child.wait_with_output().map(Some);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        child.kill()?;
        child.wait().map(|_| None)
    });
    match ran {
        Ok(Some(o)) if o.status.success() && o.stdout.starts_with(b"dw ") => Ok(()),
        Ok(Some(o)) => Err(format!("它開了又停（{}）：檔案壞了，或這台電腦不讓它跑", o.status)),
        Ok(None) => Err("它 30 秒沒有回答，已經停掉：可能被防毒軟體扣住".into()),
        Err(e) => Err(refused(e.raw_os_error(), cfg!(windows)).map_or_else(|| format!("{}：{e}", exe.display()), |said| format!("{said}（系統錯誤碼 {}）", e.raw_os_error().unwrap_or(0)))),
    }
}

/// The codes with which a system refuses to start a program, in plain words.
pub fn refused(code: Option<i32>, windows: bool) -> Option<&'static str> {
    Some(match (windows, code?) {
        (true, 4551) => "Windows 的「智慧型應用程式控制」（或公司的同類規則）擋下了它，因為它沒有簽章；檔案沒有壞",
        (true, 1260) => "這台電腦的管理規則不准跑它；檔案沒有壞",
        (true, 225) => "防毒軟體把它當成有害的程式擋下了",
        (true, 5) | (false, 13 | 1) => "系統不給它執行的權限",
        (true, 193 | 216) | (false, 8 | 86) => "檔案壞了、沒有下載完，或是別的系統的包",
        _ => return None,
    })
}

/// What still works on a computer that does not start the program. Nobody is told to turn a protection off.
fn other_way(old: bool, now: Option<&str>) -> String {
    match now {
        Some(v) => format!("走得通的路：留在現在的 {v}，它照常在擋"),
        None if old => "走得通的路：留在現在的 6.2.0，它照常在擋".into(),
        None => "走得通的路：改裝 6.2.x，它用 Python 跑，不需要這支程式（GitHub 的 Releases 選 6.2 開頭最新的一版，照那一版的 START.md 裝）".into(),
    }
}

// ---- the settings of a platform ----

/// What a platform needs the first time, with the folders of this project in it. Which hooks there are belongs to the version: its pack brings the table.
fn first(pack: &Pack, at: &Place, tree: &Path) -> Result<Value, String> {
    let platform = pack.platform.as_str();
    let all = json(&pack.root.join("tools/FIRST.json"))?.ok_or("這個包裡沒有 tools/FIRST.json")?;
    let name = tree.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "project".into());
    let fill = [("{director}", flat(&at.director)), ("{project}", flat(tree)), ("{git}", flat(at.git.as_deref().unwrap_or(&at.director))), ("{name}", name)];
    if fill.iter().any(|(_, t)| t.contains(['"', '\''])) {
        return Err("專案的路徑裡有引號，平台的設定寫不對：換一個資料夾名字再裝".into());
    }
    fn turn(v: &Value, fill: &[(&str, String); 4]) -> Value {
        match v {
            Value::String(s) => Value::String(fill.iter().fold(s.clone(), |s, (from, to)| s.replace(from, to))),
            Value::Array(a) => a.iter().map(|v| turn(v, fill)).collect(),
            Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), turn(v, fill))).collect()),
            other => other.clone(),
        }
    }
    Ok(turn(all.get(platform).unwrap_or(&Value::Null), &fill))
}

/// NEW on top of what the user HAS: his own value stays, a list gets what it does not have yet.
pub fn merge(has: &mut Value, new: &Value) {
    match (has, new) {
        (Value::Object(h), Value::Object(n)) => n.iter().for_each(|(k, v)| match h.get_mut(k) {
            Some(old) => merge(old, v),
            None => _ = h.insert(k.clone(), v.clone()),
        }),
        (Value::Array(h), Value::Array(n)) => n.iter().for_each(|v| if !h.contains(v) { h.push(v.clone()) }),
        _ => {}
    }
}

/// What the project wants otherwise, in its director_work.json: "window" (how long a conversation gets before it is summed up) and "plugins_off". A value the user has written
/// into the settings himself stays all the same.
pub fn wants(platform: &str, conf: &Value, settings: &mut Value) -> Result<(), String> {
    let Some(all) = settings.as_object_mut().filter(|_| platform == "cld") else { return Ok(()) };
    if let Some(window) = conf.get("window").filter(|w| !w.is_null()) {
        let n = window.as_u64().filter(|n| WINDOW.contains(n)).ok_or_else(|| format!("director_work.json 的 window 要寫 {} 到 {} 的整數，現在是 {window}。什麼都沒有改", WINDOW.start(), WINDOW.end()))?;
        all.insert("autoCompactWindow".into(), n.into());
        if let Some(env) = all.entry("env").or_insert_with(|| json!({})).as_object_mut() {
            env.insert("CLAUDE_CODE_AUTO_COMPACT_WINDOW".into(), n.to_string().into());
        }
    }
    let off: Map<String, Value> = conf.get("plugins_off").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|p| p.contains('@') && !p.starts_with("example-plugin@")).map(|p| (p.to_string(), Value::Bool(false))).collect();
    if !off.is_empty() {
        all.insert("enabledPlugins".into(), Value::Object(off));
    }
    Ok(())
}

/// Files a platform reads beside its settings (the two helpers with few tools), one for each working folder: where to -> where from in the pack. One that is there already,
/// or that the user has for all his projects, stays his; "agents": false in director_work.json leaves them out.
fn beside(pack: &Pack, at: &Place, conf: &Value) -> Result<Vec<(String, String)>, String> {
    let all = json(&pack.root.join("tools/FIRST.json"))?.unwrap_or_default();
    let home = health::user_home();
    let wanted = all.get(&pack.platform).and_then(|p| p.get("beside")).and_then(Value::as_object).filter(|_| conf.get("agents") != Some(&Value::Bool(false)));
    Ok(wanted.into_iter().flatten().filter_map(|(to, from)| Some((to.clone(), from.as_str()?.to_string()))).filter(|(to, _)| !home.as_ref().is_some_and(|h| h.join(to).exists() && !same(h, &at.project))).collect())
}

/// Where the hooks of a working folder stand now: does one go through dw already, or is one of DW 6.x there? And would dw turn all of those into its own?
fn wired(platform: &str, settings: &[&str], at: &Place, tree: &Path) -> Result<(Whose, bool), String> {
    let (mut found, mut all) = (Whose::Other, true);
    let mut look = |h: &Value| match whose(h, &at.director) {
        Whose::Dw => found = Whose::Dw,
        Whose::Old => {
            all &= platform == "dsh" || turns(h, &at.director);
            if found == Whose::Other {
                found = Whose::Old;
            }
        }
        Whose::Other => {}
    };
    if platform == "dsh" {
        look(&json!({"command": git_ok(tree, &["config", "--local", "--get", "hook.dw-dsh-push.command"]).unwrap_or_default()}));
    }
    for name in settings {
        each(&json(&tree.join(name))?.unwrap_or_default(), "", &mut |_, h| look(h));
    }
    Ok((found, all))
}

pub fn settings_of(platform: &str) -> &'static [&'static str] {
    match platform {
        "cld" => &[".claude/settings.local.json", ".claude/settings.json"],
        "cdx" => &[".codex/hooks.json"],
        "agy" => &[".agents/hooks.json"],
        _ => &[],
    }
}

// ---- the way back ----

/// undo.json: what was there before, written before anything is changed. A file: its old bytes lie beside it, its new sha says whether somebody changed it since.
pub struct Journal {
    folder: PathBuf,
    data: Value,
}

impl Journal {
    /// BEFORE: the version that counted; OLD: hooks of DW 6.x were there.
    fn new(dw: &Path, version: &str, before: Option<&str>, old: bool) -> Result<Journal, String> {
        let n = last(dw).map_or(1, |(n, _)| n + 1);
        let folder = dw.join("install").join(format!("{n:04}"));
        let j = Journal { folder, data: json!({"v": 1, "version": version, "before": before, "old_hooks": old, "state": "begun", "files": [], "git": []}) };
        j.keep()?;
        Ok(j)
    }
    fn keep(&self) -> Result<(), String> {
        put(&self.folder.join("undo.json"), &written(&self.data))
    }
    fn state(&mut self, state: &str) -> Result<(), String> {
        if let Some(o) = self.data.as_object_mut() {
            o.insert("state".into(), state.into());
        }
        self.keep()
    }
    fn list(&mut self, name: &str) -> Option<&mut Vec<Value>> {
        self.data.get_mut(name)?.as_array_mut()
    }
    /// Changes one file, so that it can be changed back.
    pub fn change(&mut self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let was = read(path)?;
        if was.as_deref() == Some(bytes) {
            return Ok(());
        }
        let n = self.list("files").map_or(0, |f| f.len());
        if let Some(old) = &was {
            put(&self.folder.join(format!("{n}.was")), old)?;
        }
        put(&self.folder.join(format!("{n}.now")), bytes)?;
        #[cfg(unix)]
        let mode = fs::metadata(path).ok().map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()));
        #[cfg(not(unix))]
        let mode: Option<u32> = None;
        let row = json!({"path": flat(path), "mode": mode, "wrote": format!("{n}.now"), "was": was.map(|_| format!("{n}.was")), "now": sha(bytes)});
        if let Some(files) = self.list("files") {
            files.push(row);
        }
        self.keep()?;
        put(path, bytes)
    }
    fn config(&mut self, tree: &Path, key: &str, value: &str) -> Result<(), String> {
        let was = git_ok(tree, &["config", "--local", "--get", key]);
        if let Some(all) = self.list("git") {
            all.push(json!({"tree": flat(tree), "key": key, "was": was, "now": value}));
        }
        self.keep()?;
        step();
        git_ok(tree, &["config", "--local", key, value]).map(|_| ()).ok_or_else(|| format!("git config {key} 寫不進去"))
    }
}

fn last(dw: &Path) -> Option<(u32, PathBuf)> {
    fs::read_dir(dw.join("install")).ok()?.flatten().filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path()))).max()
}

/// The version the pointer names.
fn uses(dw: &Path) -> Option<String> {
    fs::read_to_string(dw.join("current")).ok()?.lines().next().map(|l| l.trim().to_string()).filter(|v| !v.is_empty())
}

/// An install that was cut off: begun, never done, never taken back.
pub fn cut_off(dw: &Path) -> bool {
    last(dw).is_some_and(|(_, f)| !matches!(json(&f.join("undo.json")), Ok(Some(d)) if d.get("state").and_then(Value::as_str) != Some("begun")))
}

/// Takes a hook of ours out of settings that were changed since. What is left empty by it goes as well.
pub fn strip(v: &mut Value, director: &Path, who: &[Whose]) {
    match v {
        Value::Array(a) => {
            a.iter_mut().for_each(|v| strip(v, director, who));
            a.retain(|v| !(v.get("command").is_some() && who.contains(&whose(v, director))) && v.get("hooks").and_then(Value::as_array).is_none_or(|h| !h.is_empty()));
        }
        Value::Object(o) => {
            o.iter_mut().for_each(|(_, v)| strip(v, director, who));
            o.retain(|k, v| !(k.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && v.as_array().is_some_and(Vec::is_empty)));
        }
        _ => {}
    }
}

/// Takes what we had written out of something that was changed since: what is still as we wrote it and was not there before.
pub fn unmerge(has: &mut Value, wrote: &Value, was: &Value) {
    match (has, wrote) {
        (Value::Object(has), Value::Object(wrote)) => {
            for (key, ours) in wrote {
                let before = was.get(key);
                let Some(now) = has.get_mut(key) else { continue };
                if before.is_none() && now == ours {
                    has.remove(key);
                    continue;
                }
                unmerge(now, ours, before.unwrap_or(&Value::Null));
                if before.is_none() && (now.as_array().is_some_and(Vec::is_empty) || now.as_object().is_some_and(Map::is_empty)) {
                    has.remove(key);
                }
            }
        }
        (Value::Array(has), Value::Array(wrote)) => {
            let before = was.as_array().map_or(&[][..], Vec::as_slice);
            has.retain(|v| !wrote.contains(v) || before.contains(v));
        }
        _ => {}
    }
}

/// Every install that was not taken back, the oldest first.
pub fn journals(dw: &Path) -> Vec<Result<Journal, String>> {
    let mut all: Vec<PathBuf> = fs::read_dir(dw.join("install")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort();
    let open = |folder: PathBuf| Ok(Journal { data: json(&folder.join("undo.json"))?.ok_or_else(|| format!("{} 裡的 undo.json 不見了", folder.display()))?, folder });
    all.into_iter().map(open).filter(|j: &Result<Journal, String>| j.as_ref().map_or(true, |j| j.data.get("state").and_then(Value::as_str) != Some("taken back"))).collect()
}

pub fn take_back(journal: &mut Journal, director: &Path) -> Result<Vec<String>, String> {
    let word = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let mut told = Vec::new();
    for row in journal.list("git").cloned().unwrap_or_default().iter().rev() {
        let (Some(tree), Some(key)) = (word(row, "tree"), word(row, "key")) else { continue };
        match word(row, "was") {
            Some(was) => _ = git(Path::new(&tree), &["config", "--local", &key, &was]),
            None => _ = git(Path::new(&tree), &["config", "--local", "--unset", &key]),
        }
    }
    for row in journal.list("files").cloned().unwrap_or_default().iter().rev() {
        let Some(path) = word(row, "path").map(PathBuf::from) else { continue };
        swept(&path);
        let now = read(&path)?;
        let ours = now.as_ref().map(|b| sha(b)) == word(row, "now");
        let wrote = word(row, "wrote").and_then(|n| json(&journal.folder.join(n)).ok().flatten());
        let was = match word(row, "was") {
            Some(name) => Some(read(&journal.folder.join(&name))?.ok_or_else(|| format!("留底 {name} 不見了，{} 沒有動", path.display()))?),
            None => None,
        };
        if now == was {
            continue; // the install was cut off before it came to this one
        }
        match (ours, was, &now) {
            (true, Some(old), _) => {
                put(&path, &old)?;
                #[cfg(unix)]
                if let Some(mode) = row.get("mode").and_then(Value::as_u64) {
                    let mode = std::os::unix::fs::PermissionsExt::from_mode(u32::try_from(mode).unwrap_or(0o644));
                    fs::set_permissions(&path, mode).map_err(|e| why(&path, e))?;
                }
            }
            (true, None, _) => fs::remove_file(&path).map_err(|e| why(&path, e))?,
            (false, _, None) => {} // somebody took it away since
            (false, was, Some(_)) => {
                let mut hooks = 0;
                let data = if path.extension().is_some_and(|e| e == "json") { json(&path).ok().flatten() } else { None };
                if let Some(mut data) = data {
                    each(&data, "", &mut |_, h| hooks += u32::from(whose(h, director) == Whose::Dw));
                    let now = data.clone();
                    if let Some(wrote) = &wrote {
                        unmerge(&mut data, wrote, &was.and_then(|w| serde_json::from_slice(&w).ok()).unwrap_or_default());
                    }
                    strip(&mut data, director, &[Whose::Dw]);
                    if data != now {
                        put(&path, &written(&data))?;
                    }
                }
                told.push(format!("{} 裝好之後有人改過，{}", path.display(), if hooks > 0 { "只拿掉 DW 放的，其他留著" } else { "留著沒動" }));
            }
        }
    }
    if journal.data.get("made_git") == Some(&Value::Bool(true)) {
        told.extend(take_git_back(journal.data.get("project").and_then(Value::as_str).unwrap_or("")));
    }
    journal.state("taken back")?;
    Ok(told)
}

// ---- the work ----

/// A put() that was killed leaves the file it was filling beside PATH: .NAME.<process>.tmp
fn swept(path: &Path) {
    let head = format!(".{}.", path.file_name().unwrap_or_default().to_string_lossy());
    for entry in path.parent().and_then(|p| fs::read_dir(p).ok()).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.strip_prefix(&head).and_then(|r| r.strip_suffix(".tmp")).is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The repository we had opened for the only check of DeepSeek. One that was used since stays.
fn take_git_back(project: &str) -> Option<String> {
    let at = Path::new(project);
    let git = at.join(".git");
    if project.is_empty() || !git.is_dir() {
        return None;
    }
    let empty = |p: PathBuf| !fs::read_dir(p).into_iter().flatten().flatten().any(|e| !e.path().is_dir() || fs::read_dir(e.path()).into_iter().flatten().next().is_some());
    let unused = git_ok(at, &["rev-parse", "--verify", "-q", "HEAD"]).is_none() && !git.join("index").exists() && empty(git.join("objects")) && git_ok(at, &["remote"]).is_none_or(|r| r.is_empty());
    if unused && fs::remove_dir_all(&git).is_ok() { None } else { Some("安裝時開的 git 你已經用過了，留著".into()) }
}

/// Runs dw itself: the one of the version that comes, or the one the project uses.
pub fn dw(exe: &Path, words: &[&str], project: &Path, director: &Path) -> Result<String, String> {
    #[cfg(unix)]
    if let Ok(meta) = fs::metadata(exe) {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        if mode & 0o100 == 0 {
            let _ = fs::set_permissions(exe, fs::Permissions::from_mode(mode | 0o755)); // dw 7.0.0 writes its second program without the right to run
        }
    }
    // dw 7.0.0 writes a file of settings anew and forgets who may read it
    #[cfg(unix)]
    let rights: Vec<(PathBuf, fs::Permissions)> = ["cld", "cdx", "agy"].iter().flat_map(|p| settings_of(p)).map(|f| project.join(f)).filter_map(|p| fs::metadata(&p).ok().map(|m| (p, m.permissions()))).collect();
    let done = Command::new(exe).args(words).arg("--project").arg(project).arg("--director").arg(director).output().map_err(|e| format!("{} 開不起來：{e}", exe.display()))?;
    #[cfg(unix)]
    for (path, had) in rights.into_iter().filter(|(p, _)| p.is_file()) {
        fs::set_permissions(&path, had).map_err(|e| why(&path, e))?;
    }
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if done.status.success() { Ok(text(&done.stdout)) } else { Err(format!("{}{}", text(&done.stdout), text(&done.stderr)).trim_start_matches("DW: ").to_string()) }
}

/// One install at a time; the lock of the system is open again when the program that held it is gone.
pub fn lock(dw: &Path) -> Result<fs::File, String> {
    fs::create_dir_all(dw).map_err(|e| why(dw, e))?;
    let path = dw.join("install.lock");
    let file = fs::File::create(&path).map_err(|e| why(&path, e))?;
    file.try_lock().map_err(|_| "另一個安裝正在跑，等它做完再跑一次".to_string())?;
    Ok(file)
}

/// The settings of TREE as they will be: first made in a folder of its own, where dw turns the hooks into calls of its starter, so that no conversation ever sees a hook
/// that leads nowhere.
fn prepared(at: &Place, tree: &Path, pack: &Pack, n: usize) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let stage = at.director.join("dw").join("stage").join(format!("{}-{n}", std::process::id()));
    let mut made = first(pack, at, tree)?;
    if let Some(settings) = made.get_mut("settings") {
        wants(&pack.platform, &json(&at.director.join("director_work.json"))?.unwrap_or_default(), settings)?;
    }
    let exe = pack.root.join(PROGRAM);
    let result = (|| {
        let mut out = Vec::new();
        private(&stage)?;
        if let Some(file) = made.get("file").and_then(Value::as_str) {
            let mut data = json(&tree.join(file))?.unwrap_or_else(|| Value::Object(Map::new()));
            if !data.is_object() {
                return Err(format!("{} 不是設定檔的樣子，沒有動它", tree.join(file).display()));
            }
            strip(&mut data, &at.director, &[Whose::Old]);
            merge(&mut data, made.get("settings").unwrap_or(&Value::Null));
            put(&stage.join(file), &written(&data))?;
            dw(&exe, &["switch", "--pack", &flat(&pack.root)], &stage, &at.director)?;
            out.push((tree.join(file), read(&stage.join(file))?.unwrap_or_default()));
            for path in settings_of(&pack.platform).iter().filter(|f| **f != file).map(|f| tree.join(f)) {
                let Some(mut data) = json(&path)? else { continue };
                let was = data.clone();
                strip(&mut data, &at.director, &[Whose::Old]);
                if data != was {
                    out.push((path, written(&data)));
                }
            }
        } else if let Some(keys) = made.get("git").and_then(Value::as_object) {
            git_ok(&stage, &["init", "-q"]).ok_or("這台電腦沒有 git：DeepSeek 只有推送前的檢查，要靠 git 才接得上。先裝 git（git-scm.com），再跑一次同一行")?;
            for (key, value) in keys {
                git_ok(&stage, &["config", "--local", key, value.as_str().unwrap_or("")]).ok_or("git config 寫不進去")?;
            }
            dw(&exe, &["switch", "--pack", &flat(&pack.root)], &stage, &at.director)?;
            for key in keys.keys() {
                out.push((PathBuf::from(key), git_ok(&stage, &["config", "--local", "--get", key]).unwrap_or_default().into_bytes()));
            }
        }
        Ok(out)
    })();
    let _ = fs::remove_dir_all(&stage);
    let _ = fs::remove_dir(at.director.join("dw").join("stage"));
    result
}

/// What the line of the release page left in DIRECTOR/get: the archive, and the pack beside it. Windows deletes no program that runs: that one goes the next time.
pub fn sweep(director: &Path) {
    let get = director.join("get");
    let _ = fs::remove_file(get.join("dw.tgz"));
    for pack in fs::read_dir(&get).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("dw-")) {
        for entry in fs::read_dir(pack.path()).into_iter().flatten().flatten() {
            let _ = if entry.path().is_dir() { fs::remove_dir_all(entry.path()) } else { fs::remove_file(entry.path()) };
        }
        let _ = fs::remove_dir(pack.path());
    }
    let _ = fs::remove_dir(get);
}

pub fn install(words: &Words) -> Result<(String, i32), String> {
    let at = place(Path::new(words.get("--project").unwrap_or(".")), words.get("--director").map(Path::new))?;
    if words.has("--undo") {
        return undo(&at);
    }
    let here = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_default();
    let pack = pack(words.get("--pack").map(Path::new).unwrap_or(&here))?;
    let (files, dwd) = (settings_of(&pack.platform), at.director.join("dw"));
    let (mut fresh, mut old) = (Vec::new(), false);
    for tree in &at.trees {
        match wired(&pack.platform, files, &at, tree)? {
            (Whose::Other, _) => fresh.push(tree.clone()),
            (Whose::Old, all) => {
                old = true;
                if !all {
                    fresh.push(tree.clone()); // written in a way dw would leave as it is: they are taken out, and the folder is wired as a new one
                }
            }
            (Whose::Dw, _) => {}
        }
    }
    if let Err(wrong) = starts(&pack) {
        return Err(format!("{} 的程式在這台電腦跑不起來：{wrong}\n什麼都沒有改。系統的保護不用關，重試也不會變好\n{}", pack.version, other_way(old, uses(&dwd).as_deref())));
    }
    // what is going to change, before anything does
    let missing: Vec<&(&str, From)> = START.iter().filter(|(n, _)| at.director.join(n).symlink_metadata().is_err()).collect();
    let mut lines = vec![format!("DW {} → {}", pack.version, flat(&at.project))];
    lines.push(format!("  會放進 DIRECTOR/dw：這一版的程式{}", if dwd.join("current").is_file() { "；舊的一版整個留著" } else { "" }));
    if !missing.is_empty() {
        lines.push(format!("  會新增 DIRECTOR/：{}", missing.iter().map(|m| m.0).collect::<Vec<_>>().join("、")));
    }
    for tree in &at.trees {
        let new = fresh.contains(tree);
        let what = match files.first() {
            Some(f) => format!("{}{}", flat(&tree.join(f)), if tree.join(f).is_file() { "（原本的內容留著，另外留底）" } else { "（新的檔）" }),
            None if pack.platform == "dsh" => format!("{} 的 git 設定：推送前的檢查", tree.display()),
            None => continue,
        };
        lines.push(format!("  {} {what}", if new { "會接上" } else { "已經接著，改成用這一版：" }));
    }
    if opens_git(&at, &pack) {
        lines.push("  會在這個資料夾開一個 git（git init）：這個平台的檢查要有 git 才能用".into());
    }
    if at.git.is_some() {
        lines.push("  會讓 git 看不到 DIRECTOR/ 和上面的設定檔".into());
    }
    lines.push("  不會動：你的使用者設定、其他專案、你原本的掛鉤".into());
    if words.has("--dry-run") {
        lines.push("DW_INSTALL: DRY_RUN 還沒有改任何東西".into());
        return Ok((lines.join("\n"), 0));
    }
    let _lock = lock(&dwd)?;
    for copies in ["install", "before"] {
        private(&dwd.join(copies))?;
    }
    if cut_off(&dwd)
        && let Some((_, folder)) = last(&dwd)
    {
        let data = json(&folder.join("undo.json"))?.unwrap_or_else(|| json!({"files": [], "git": []}));
        take_back(&mut Journal { folder, data }, &at.director)?; // the one before was cut off: begin from where it began
        println!("  上一次安裝做到一半就停了，先恢復成它開始之前的樣子");
    }
    let before = uses(&dwd);
    let mut journal = Journal::new(&dwd, &pack.version, before.as_deref(), old)?;
    match work(&at, &pack, &fresh, &missing, &mut journal) {
        Ok(mut told) => {
            // the same version once more, and nothing was missing: there is nothing to take back
            let same = before.as_ref() == Some(&pack.version) && !old && ["files", "git"].iter().all(|l| journal.list(l).is_none_or(|a| a.is_empty()));
            if same { fs::remove_dir_all(&journal.folder).map_err(|e| why(&journal.folder, e))? } else { journal.state("done")? }
            let (bad, guard, said) = health::after_install(&at, &pack.platform);
            if bad && same {
                return Ok((format!("{said}\nDW_INSTALL: FAIL 這一版本來就裝著｜保護：沒有開"), 1));
            }
            if bad {
                let back = back(&at, &mut journal).unwrap_or_else(|e| vec![format!("退不回去：{e}")]);
                return Ok((format!("{said}\n{}\nDW_INSTALL: FAIL 裝好後試了一次，結果不對（上面第 1 件）。{KEPT}｜保護：和安裝之前一樣", back.join("\n")), 1));
            }
            told.push(said);
            clear_old(&dwd);
            sweep(&at.director);
            told.push(match guard.word {
                "OK" => "裝好了，危險的事會先停下來問你。想拿掉就說：移除 DW。",
                "WAIT_FOR_YOU" | "NOT_TRIED" => "裝好了。想拿掉就說：移除 DW。",
                _ => "程式放好了，可是還沒有在擋。",
            }.into());
            told.push(format!("DW_INSTALL: {} {}｜保護：{}｜程式：{}", guard.word, pack.version, guard.text, flat(&dwd.join("spare").join(PROGRAM))));
            Ok((told.iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join("\n"), i32::from(guard.word == "NOT_ON")))
        }
        Err(wrong) => {
            let back = back(&at, &mut journal).unwrap_or_else(|e| vec![format!("退不回去：{e}")]);
            Err([vec![wrong, KEPT.into()], back].concat().join("\n"))
        }
    }
}

/// The folders of versions nobody can come back to: not the one in use, nor the two dw can go back to, nor one an open conversation still uses.
fn clear_old(dw: &Path) {
    let mut needed: Vec<String> = fs::read_to_string(dw.join("current")).unwrap_or_default().lines().take(3).map(|l| l.trim().to_string()).collect();
    if needed.first().is_none_or(String::is_empty) {
        return;
    }
    for pin in fs::read_dir(dw.join("sessions")).into_iter().flatten().flatten() {
        let Ok(text) = fs::read_to_string(pin.path()) else { return }; // not known: nothing goes
        needed.push(text.trim().to_string());
    }
    for entry in fs::read_dir(dw.join("versions")).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        let gone = dw.join("versions").join(format!("{name}.part")); // what dw itself calls a folder that is not whole; one that is in use cannot be renamed
        if path.is_dir() && !name.ends_with(".part") && !needed.contains(&name) && fs::rename(&path, &gone).is_ok() {
            let _ = fs::remove_dir_all(gone);
        }
    }
}

/// A folder without git, and checks that are none there: DeepSeek has only the one before a push, and the one of Codex 6.x stops everything where it finds no git.
fn opens_git(at: &Place, pack: &Pack) -> bool {
    at.git.is_none() && json(&pack.root.join("tools/FIRST.json")).ok().flatten().is_some_and(|all| all.pointer(&format!("/{}/needs_git", pack.platform)) == Some(&Value::Bool(true)))
}

fn work(at: &Place, pack: &Pack, fresh: &[PathBuf], missing: &[&(&str, From)], journal: &mut Journal) -> Result<Vec<String>, String> {
    let (mut told, exe) = (Vec::new(), pack.root.join(PROGRAM));
    let first = settings_of(&pack.platform).first();
    let beside = beside(pack, at, &json(&at.director.join("director_work.json"))?.unwrap_or_default())?;
    // the version comes in and the new settings are made before one of the real files is touched
    let mut ready = Vec::new();
    for (n, tree) in fresh.iter().enumerate() {
        ready.push((tree, prepared(at, tree, pack, n)?));
    }
    for (name, from) in missing {
        let bytes = match from {
            From::Text(t) => t.replace("\r\n", "\n").into_bytes(),
            From::Pack(p) => read(&pack.root.join(p))?.ok_or_else(|| format!("這個包裡沒有 {p}"))?,
        };
        journal.change(&at.director.join(name), &bytes)?;
    }
    if opens_git(at, pack) {
        if let Some(o) = journal.data.as_object_mut() {
            o.extend([("made_git".to_string(), Value::Bool(true)), ("project".to_string(), flat(&at.project).into())]);
        }
        journal.keep()?;
        step();
        git_ok(&at.project, &["init", "-q"]).ok_or("這個資料夾開不了 git；這個平台的檢查要有 git 才能用。沒裝過就先裝 git（git-scm.com），再跑一次同一行")?;
    }
    if at.git.is_none() && !at.director.join(".gitignore").exists() {
        put(&at.director.join(".gitignore"), b"*\n")?; // for the day a git is made here
    }
    if at.git.is_some() || opens_git(at, pack) {
        let more: Vec<String> = beside.iter().map(|(to, _)| to.clone()).collect();
        let rows = hide::hide(&at.project, &first.into_iter().copied().collect::<Vec<_>>(), &more, false)?;
        told.extend(rows.iter().filter(|r| r.state == hide::State::Fail).map(hide::Row::line));
    }
    for (to, from) in &beside {
        let bytes = read(&pack.root.join(from))?.ok_or_else(|| format!("這個包裡沒有 {from}"))?;
        for to in at.trees.iter().map(|t| t.join(to)).filter(|t| t.symlink_metadata().is_err()) {
            journal.change(&to, &bytes)?;
        }
    }
    for (tree, all) in ready {
        for (to, bytes) in all {
            if pack.platform == "dsh" {
                journal.config(tree, &flat(&to), &String::from_utf8_lossy(&bytes))?;
            } else {
                journal.change(&to, &bytes)?;
            }
        }
    }
    if pack.platform == "dsh" {
        crate::push::put_in(&at.project, journal)?;
    }
    // every folder that has hooks of DW already, the project itself last: the repair line dw keeps names it. A new one was wired when its settings were made; each
    // switch tries the version once more, which is most of the time an install takes, so for a new project only that line is put right
    for tree in at.trees.iter().filter(|t| !fresh.contains(t)) {
        dw(&exe, &["switch", "--pack", &flat(&pack.root)], tree, &at.director)?;
    }
    if fresh.contains(&at.project) {
        let _ = dw(&exe, &["doctor", "--repair"], &at.project, &at.director); // what is still wrong is seen by the look at the end
    }
    Ok(told)
}

/// Is a hook still there that goes through dw? The others are as they were already.
fn has_dw(at: &Place, tree: &Path) -> bool {
    ["cld", "cdx", "agy", "dsh"].iter().any(|p| !matches!(wired(p, settings_of(p), at, tree), Ok((Whose::Old | Whose::Other, _))))
}

/// Back to what was there before this install: the files it changed, and the version before when there was one.
fn back(at: &Place, journal: &mut Journal) -> Result<Vec<String>, String> {
    let dwd = at.director.join("dw");
    let exe = dwd.join("spare").join(PROGRAM);
    let word = |k: &str| journal.data.get(k).and_then(Value::as_str).map(str::to_string);
    let (version, before, old) = (word("version"), word("before"), journal.data.get("old_hooks") == Some(&Value::Bool(true)));
    let mut told = take_back(journal, &at.director)?;
    if before.is_some() && before != version && uses(&dwd) == version {
        told.push(dw(&exe, &["rollback"], &at.project, &at.director)?);
    } else if before.is_none() && old {
        for tree in at.trees.iter().filter(|t| has_dw(at, t)) {
            told.push(dw(&exe, &["rollback", "--off"], tree, &at.director)?);
        }
    }
    Ok(told)
}

fn undo(at: &Place) -> Result<(String, i32), String> {
    let dwd = at.director.join("dw");
    // the newest one that still stands; one that cannot be read is not passed over
    let Some(journal) = journals(&dwd).pop() else {
        return Err("這個專案沒有用 dw install 裝過，或都已經退回了，沒有東西可以退".into());
    };
    let _lock = lock(&dwd)?;
    let mut journal = journal?;
    let word = |k: &str| journal.data.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (version, before, six) = (word("version"), word("before"), journal.data.get("old_hooks") == Some(&Value::Bool(true)));
    let mut told = back(at, &mut journal)?;
    let guard = if before.is_empty() && !six { "關了，DW 不再擋任何動作".into() } else { format!("回到 {}，照它原本的樣子", if before.is_empty() { "6.x" } else { &before }) };
    told.push(format!("DW_UNDO: OK {version} 的{KEPT}，要整個清掉用 dw remove｜保護：{guard}"));
    Ok((told.join("\n"), 0))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn what_the_user_has_stays() {
        let mut has = json!({"env": {"A": "mine"}, "permissions": {"deny": ["x"]}, "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "mine.sh"}]}]}, "n": 5});
        let new = json!({"env": {"A": "ours", "B": "1"}, "permissions": {"deny": ["x", "y"]}, "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "ours"}]}]}, "n": 4});
        merge(&mut has, &new);
        assert_eq!(has, json!({"env": {"A": "mine", "B": "1"}, "permissions": {"deny": ["x", "y"]},
            "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "mine.sh"}]}, {"hooks": [{"type": "command", "command": "ours"}]}]}, "n": 5}));
        let once = has.clone();
        merge(&mut has, &new);
        assert_eq!(has, once);
    }

    #[test]
    fn only_our_hooks_are_taken_out() {
        let d = Path::new("/p/DIRECTOR");
        let ours = json!({"command": "sh '/p/DIRECTOR/dw/guard.sh' cld gate Stop-1"});
        let mut v = json!({"hooks": {"Stop": [{"hooks": [ours.clone()]}], "PreToolUse": [{"hooks": [ours, {"command": "mine.sh"}]}]}, "x": []});
        strip(&mut v, d, &[Whose::Dw]);
        assert_eq!(v, json!({"hooks": {"PreToolUse": [{"hooks": [{"command": "mine.sh"}]}]}, "x": []}));
    }

    #[test]
    fn whose_hook() {
        let d = Path::new("/p/DIRECTOR");
        for (line, want) in [("python \"/p/DIRECTOR/tools/a.py\"", Whose::Old), ("sh /p/DIRECTOR/dw/guard.sh x", Whose::Dw), ("python DIRECTOR/tools/a.py", Whose::Old), ("python 'DIRECTOR\\tools\\a.py'", Whose::Old), ("DIRECTOR/adapters/a.sh", Whose::Old),
            ("python \"$CLAUDE_PROJECT_DIR/DIRECTOR/tools/a.py\"", Whose::Old), ("python \"${CLAUDE_PROJECT_DIR}\"/DIRECTOR/tools/a.py", Whose::Old), ("x --log=/p/DIRECTOR/tools/a", Whose::Old),
            ("python /other/DIRECTOR/tools/a.py", Whose::Other), ("python /copy/p/DIRECTOR/tools/a.py", Whose::Other), ("python \"/a b/p/DIRECTOR/tools/a.py\"", Whose::Other),
            ("python OLD_DIRECTOR/tools/a.py", Whose::Other), ("python tools/a.py", Whose::Other), ("x.sh", Whose::Other)] {
            assert_eq!(whose(&json!({"command": line}), d), want, "{line}");
        }
    }
}
