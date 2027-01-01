//! Version folders and the pointer. A version is put in once and not changed; DIRECTOR/dw/current says which one counts.
//! Every change is a whole file put in place by one rename: whoever stops in between leaves the old version or the new one.
use crate::{facts, guard, wire};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub const EXE: &str = if cfg!(windows) { "dw.exe" } else { "dw" };
const PARTS: [&str; 2] = ["tools", "adapters"];
const PIN_DAYS: u64 = 30;

// ---- changes on the disk ----

/// For the test of a switch that is killed: a debug build ends before its n-th change. A release build knows no such word.
fn step() {
    #[cfg(debug_assertions)]
    {
        use std::sync::atomic::{AtomicU32, Ordering};
        static DONE: AtomicU32 = AtomicU32::new(1);
        let n = DONE.fetch_add(1, Ordering::SeqCst);
        if std::env::var("DW_TEST_STOP_AT").is_ok_and(|at| at == n.to_string()) {
            std::process::exit(77);
        }
    }
}

fn why(path: &Path, e: std::io::Error) -> String {
    format!("{}：{e}", path.display())
}

/// Puts a whole file in place. Somebody who reads it at this moment makes Windows refuse: again, for about two seconds.
pub fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let new = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    step();
    if let Some(up) = path.parent() {
        fs::create_dir_all(up).map_err(|e| why(up, e))?;
    }
    let mut file = fs::File::create(&new).map_err(|e| why(&new, e))?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|e| why(&new, e))?;
    drop(file);
    step();
    if name == EXE && path.exists() && fs::rename(&new, path).is_err() {
        // Windows: a program that runs cannot be written over, but it can be moved; tidy() takes it away later
        let _ = fs::rename(path, path.with_file_name(format!(".{name}.{}.old.tmp", std::process::id())));
    } else if !new.exists() {
        return Ok(());
    }
    rename(&new, path)
}

fn rename(from: &Path, to: &Path) -> Result<(), String> {
    for wait in 1..=20 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if wait == 20 => return Err(why(to, e)),
            Err(_) => std::thread::sleep(Duration::from_millis(10 * wait)),
        }
    }
    Ok(())
}

pub fn put_if_other(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|b| b == bytes) { Ok(()) } else { put(path, bytes) }
}

// ---- names ----

/// A name that is safe as a file name; another text gives another name.
pub fn safe_name(text: &str) -> String {
    let fine = !text.is_empty() && text.len() <= 80 && text.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    if fine { text.to_string() } else { format!("x{}", hex(text.as_bytes()).get(..32).unwrap_or("")) }
}

pub fn version_name(text: &str) -> Option<String> {
    let fine = !text.is_empty() && text.len() <= 80 && !text.starts_with(['.', '-']) && text.bytes().all(|c| c.is_ascii_alphanumeric() || b".+_-".contains(&c));
    fine.then(|| text.to_string())
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

// ---- the pointer ----

/// Four lines of plain text, so that cmd and sh can read it: the version, the one before, the one a rollback left, when.
#[derive(Clone, Debug, PartialEq)]
pub struct Pointer {
    pub version: String,
    pub before: Option<String>,
    pub left: Option<String>,
}

pub fn pointer(dw: &Path) -> Result<Pointer, &'static str> {
    let text = fs::read_to_string(dw.join("current")).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "沒有指標檔 current" } else { "指標檔 current 讀不到" })?;
    let mut lines = text.lines().map(|l| version_name(l.trim()));
    let version = lines.next().flatten().ok_or("指標檔 current 壞了")?;
    Ok(Pointer { version, before: lines.next().flatten(), left: lines.next().flatten() })
}

fn point(dw: &Path, p: &Pointer) -> Result<(), String> {
    let end = if cfg!(windows) { "\r\n" } else { "\n" };
    let name = |v: &Option<String>| v.clone().unwrap_or_else(|| "-".into());
    let text = [p.version.clone(), name(&p.before), name(&p.left), facts::stamp(facts::now()), String::new()].join(end);
    put(&dw.join("current"), text.as_bytes())
}

/// A new pointer where the old one is gone.
pub fn point_at(dw: &Path, version: &str, before: Option<String>) -> Result<(), String> {
    point(dw, &Pointer { version: version.into(), before, left: None })
}

pub fn home(dw: &Path, version: &str) -> PathBuf {
    dw.join("versions").join(version)
}

/// The version this conversation began with. A version a rollback left is left by everybody: it was the broken one.
pub fn version_for(dw: &Path, session: &str, now: &Pointer) -> String {
    if session.is_empty() {
        return now.version.clone();
    }
    let pin = dw.join("sessions").join(safe_name(session));
    match fs::read_to_string(&pin) {
        Ok(text) => version_name(text.trim()).filter(|v| Some(v) != now.left.as_ref()).unwrap_or_else(|| now.version.clone()),
        Err(_) => {
            let _ = fs::create_dir_all(dw.join("sessions"));
            if let Ok(mut file) = fs::OpenOptions::new().write(true).create_new(true).open(&pin) {
                let _ = file.write_all(now.version.as_bytes());
            }
            now.version.clone()
        }
    }
}

// ---- what a version holds ----

/// FILES of a version folder: where it came from, and every file with its size and sha256.
pub struct Listing {
    pub from: PathBuf,
    pub exe: PathBuf,
    pub files: BTreeMap<String, (u64, String)>,
}

pub fn listing(home: &Path) -> Option<Listing> {
    let text = fs::read_to_string(home.join("FILES")).ok()?;
    let mut lines = text.lines();
    let from = lines.next()?.strip_prefix("from\t")?;
    let exe = lines.next()?.strip_prefix("exe\t")?;
    let mut files = BTreeMap::new();
    for line in lines {
        let mut part = line.splitn(3, '\t');
        let (size, sha, name) = (part.next()?.parse().ok()?, part.next()?.to_string(), part.next()?.to_string());
        files.insert(name, (size, sha));
    }
    // the last line is the number of files: a list that was cut off is no list
    let end: (u64, String) = files.remove("end")?;
    (end.0 as usize == files.len() && files.contains_key(EXE)).then(|| Listing { from: from.into(), exe: exe.into(), files })
}

/// A file that is missing or has another size; names and sizes only, nothing is read (a few milliseconds, at every action).
pub fn missing(home: &Path, list: &Listing) -> Option<String> {
    let mut folders: BTreeMap<&str, Vec<(&str, u64)>> = BTreeMap::new();
    for (path, (size, _)) in &list.files {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        folders.entry(folder).or_default().push((name, *size));
    }
    for (folder, files) in folders {
        let there: BTreeMap<String, u64> = fs::read_dir(home.join(folder)).into_iter().flatten().flatten()
            .filter_map(|e| Some((e.file_name().to_string_lossy().into_owned(), e.metadata().ok()?.len()))).collect();
        if let Some((name, _)) = files.iter().find(|(name, size)| there.get(*name) != Some(size)) {
            return Some(format!("{folder}/{name}"));
        }
    }
    None
}

/// Every file whose content is not the one of the list.
pub fn damaged(home: &Path, list: &Listing) -> Vec<String> {
    list.files.iter().filter(|(path, (_, sha))| fs::read(home.join(path)).map(|b| hex(&b)).ok().as_ref() != Some(sha)).map(|(p, _)| p.clone()).collect()
}

/// Is this the very program one of the versions here was put in with?
pub fn came_with(dw: &Path, exe: &Path) -> bool {
    let Ok(bytes) = fs::read(exe) else { return false };
    let sha = hex(&bytes);
    let homes = fs::read_dir(dw.join("versions")).into_iter().flatten().flatten();
    homes.filter_map(|h| listing(&h.path())).any(|l| l.files.get(EXE).is_some_and(|f| f.1 == sha))
}

fn walk(root: &Path, folder: &str, out: &mut Vec<String>) -> Result<(), String> {
    let at = root.join(folder);
    for entry in fs::read_dir(&at).map_err(|e| why(&at, e))? {
        let entry = entry.map_err(|e| why(&at, e))?;
        let name = entry.file_name().into_string().map_err(|_| format!("{}：檔名讀不懂", entry.path().display()))?;
        if name == "__pycache__" || name.ends_with(".pyc") || name.ends_with(".tmp") {
            continue;
        }
        let path = format!("{folder}/{name}");
        if entry.path().is_dir() { walk(root, &path, out)? } else { out.push(path) }
    }
    Ok(())
}

// ---- switch ----

/// Where the files of the new version are: a folder with VERSION, tools/, adapters/ and maybe dw; or the DIRECTOR folder of the project.
struct Pack {
    root: PathBuf,
    exe: PathBuf,
    version: String,
}

fn pack(dw: &Path, given: Option<PathBuf>) -> Result<Pack, String> {
    let root = given.unwrap_or_else(|| dw.parent().unwrap_or(dw).to_path_buf());
    let root = std::path::absolute(&root).map_err(|e| why(&root, e))?;
    if !root.join("tools").is_dir() {
        return Err(format!("{} 裡沒有 tools 資料夾，不是 DW 的版本", root.display()));
    }
    let named = fs::read_to_string(root.join("VERSION")).ok().map(|t| t.trim_start_matches('\u{feff}').trim().to_string());
    let installed = || crate::platform::parse(&fs::read(root.join("tools/INSTALL_MANIFEST.json")).ok()?)?.get("version")?.as_str().map(str::to_string);
    let version = named.or_else(installed).and_then(|v| version_name(&v)).ok_or_else(|| format!("{} 裡看不出版本（VERSION 或 tools/INSTALL_MANIFEST.json）", root.display()))?;
    let own = root.join(EXE);
    let exe = if own.is_file() { own } else { std::env::current_exe().map_err(|e| e.to_string())? };
    Ok(Pack { root, exe, version })
}

/// Puts the version folder in place, whole, under its name; one that is there and whole is used as it is.
fn into_store(dw: &Path, pack: &Pack) -> Result<PathBuf, String> {
    let home = home(dw, &pack.version);
    let mut names = Vec::new();
    for part in PARTS {
        if pack.root.join(part).is_dir() {
            walk(&pack.root, part, &mut names)?;
        }
    }
    if home.exists() {
        let list = kept_listing(dw, &pack.version)?;
        mend(dw, &home, &list)?;
        let other = names.iter().find(|n| fs::read(pack.root.join(n)).map(|b| hex(&b)).ok().as_ref() != list.files.get(*n).map(|f| &f.1));
        return match other {
            Some(n) => Err(format!("{} 已經裝過，但內容和這次給的不一樣（{n}）。同一個版本號只能有一種內容：給新的版本號再裝", pack.version)),
            None => Ok(home),
        };
    }
    let part = home.with_file_name(format!(".{}.{}.part", pack.version, std::process::id()));
    let mut list = format!("from\t{}\nexe\t{}\n", pack.root.display(), pack.exe.display());
    let mut copy = |from: &Path, name: &str| -> Result<(), String> {
        let to = part.join(name);
        if let Some(up) = to.parent() {
            fs::create_dir_all(up).map_err(|e| why(up, e))?;
        }
        step();
        let (size, sha) = (fs::copy(from, &to).map_err(|e| why(from, e))?, hex(&fs::read(&to).map_err(|e| why(&to, e))?));
        list += &format!("{size}\t{sha}\t{name}\n");
        Ok(())
    };
    for name in &names {
        copy(&pack.root.join(name), name)?;
    }
    copy(&pack.exe, EXE)?;
    list += &format!("{}\t-\tend\n", names.len() + 1);
    put(&part.join("FILES"), list.as_bytes())?;
    step();
    rename(&part, &home)?;
    kept_listing(dw, &pack.version)?;
    Ok(home)
}

/// The listing of a version, with its copy in spare/: whichever of the two is gone is written again from the other.
pub fn kept_listing(dw: &Path, version: &str) -> Result<Listing, String> {
    let (home, spare) = (home(dw, version), dw.join("spare").join(format!("FILES-{version}")));
    if let Some(list) = listing(&home) {
        put_if_other(&spare, &fs::read(home.join("FILES")).map_err(|e| why(&home, e))?)?;
        return Ok(list);
    }
    if let Ok(text) = fs::read(&spare) {
        put(&home.join("FILES"), &text)?;
    }
    listing(&home).ok_or_else(|| format!("{version} 的檔案清單不見了，也沒有備份：重新下載這一版，改用新的版本號再 dw switch --pack"))
}

/// Puts back every file that is not as the list says, one by one: the folder may be in use, so it is not moved.
pub fn mend(dw: &Path, home: &Path, list: &Listing) -> Result<Vec<String>, String> {
    let bad = damaged(home, list);
    let director = dw.parent().unwrap_or(dw).to_path_buf();
    let mut places = vec![list.from.clone(), director];
    places.extend(fs::read_dir(dw.join("versions")).into_iter().flatten().flatten().map(|e| e.path()));
    for name in &bad {
        let want = list.files.get(name).map(|f| f.1.as_str()).unwrap_or("");
        let mut from: Vec<PathBuf> = places.iter().map(|p| p.join(name)).collect();
        if name == EXE {
            from.extend([dw.join("spare").join(EXE), list.exe.clone(), std::env::current_exe().unwrap_or_default()]);
        }
        let (path, bytes) = from.into_iter().filter_map(|p| fs::read(&p).ok().map(|b| (p, b))).find(|(_, b)| hex(b) == want)
            .ok_or_else(|| format!("{name} 壞了，也找不到一份好的：重新下載這一版，再跑 dw switch --pack"))?;
        put(&home.join(name), &bytes)?;
        if let Ok(meta) = fs::metadata(&path) {
            let _ = fs::set_permissions(home.join(name), meta.permissions());
        }
    }
    Ok(bad)
}

/// Starts the new version once before it counts: does its dw start, does its guard let `git status` through and stop a forced push?
fn try_out(home: &Path) -> Result<(), String> {
    let said = Command::new(home.join(EXE)).arg("version").stdin(Stdio::null()).output();
    if !said.as_ref().is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"dw ")) {
        return Err("新版的 dw 起不來，沒有換，現在還是舊版".into());
    }
    let (guard, rules) = (home.join("tools/safe_hook_guard.py"), home.join("tools/guard_rules.json"));
    if !guard.is_file() {
        return Ok(()); // a version whose checks are not Python
    }
    let python = crate::hook::find_python("python").ok_or("找不到 Python，新版的檢查沒辦法試跑，沒有換，現在還是舊版")?;
    for (line, want) in [("git status", 0), ("git push --force origin main", 2)] {
        let place = std::env::temp_dir();
        let call = serde_json::json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": line}, "cwd": place});
        let mut child = Command::new(&python).args(["-I", "-X", "utf8"]).arg(&guard).arg("--rules").arg(&rules).args(["--mode", "block"])
            .env("DW_HOOK_SAMPLE", "1").current_dir(&place).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(call.to_string().as_bytes());
        }
        let code = child.wait().map_err(|e| e.to_string())?.code();
        if code != Some(want) {
            return Err(format!("新版試跑不對（{line} 應該回 {want}，回了 {code:?}），沒有換，現在還是舊版"));
        }
    }
    Ok(())
}

/// The starter and its lists, twice: in DIRECTOR/dw and in DIRECTOR/dw/spare, so that one file less stops nothing. And a second dw in spare/, for the
/// repair line: the folder the version came from is often a download that is gone by then.
pub fn starter(dw: &Path, exe: &Path, project: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let dos = |t: &str| t.replace("\r\n", "\n").replace('\n', "\r\n");
    let own = guard::own_files();
    let for_findstr = |list: &str| {
        let mut out = String::new();
        for line in list.lines() {
            let line = line.replace('"', "\\\"");
            out += &format!("{line}\n");
            if let Some(word) = line.strip_prefix("\\<") {
                out += &format!("\\\\[nrt]{word}\n"); // behind a line break of the action: ls\nrm
            }
        }
        dos(&out)
    };
    // two lines: the second one is for when the dw in spare/ itself is gone
    let line = |exe: &Path| format!("\"{}\" doctor --repair --project \"{}\"\n", exe.to_string_lossy().replace('\\', "/"), project.to_string_lossy().replace('\\', "/"));
    let repair = line(&dw.join("spare").join(EXE)) + &line(exe);
    let files = [
        ("guard.cmd", dos(include_str!("../data/guard.cmd"))),
        ("guard.sh", include_str!("../data/guard.sh").replace("\r\n", "\n")),
        ("stop_words.txt", for_findstr(guard::STOP_WORDS)),
        ("own_files.txt", for_findstr(&own)),
        ("stop_words_posix.txt", guard::STOP_WORDS.replace("\r\n", "\n")),
        ("own_files_posix.txt", own),
        ("repair.txt", repair),
    ];
    let twice = |(name, text): (&str, String)| [(dw.join("spare").join(name), text.clone().into_bytes()), (dw.join(name), text.into_bytes())];
    let program = fs::read(exe).ok().map(|b| (dw.join("spare").join(EXE), b));
    files.into_iter().flat_map(twice).chain(program).collect()
}

/// The lock of the system: it is open again when the program that held it is gone, however it ended.
fn lock(dw: &Path) -> Result<fs::File, String> {
    fs::create_dir_all(dw).map_err(|e| why(dw, e))?;
    let path = dw.join("switch.lock");
    let file = fs::File::create(&path).map_err(|e| why(&path, e))?;
    file.try_lock().map_err(|_| "另一個 dw 正在換版，等它做完再跑一次".to_string())?;
    Ok(file)
}

pub fn switch(project: &Path, dw: &Path, given: Option<PathBuf>) -> Result<String, String> {
    let pack = pack(dw, given)?;
    let _lock = lock(dw)?;
    let home = into_store(dw, &pack)?;
    try_out(&home)?;
    for (path, text) in starter(dw, &home.join(EXE), project) {
        put_if_other(&path, &text)?;
    }
    let old = pointer(dw).ok();
    let new = match &old {
        Some(p) if p.version == pack.version => p.clone(),
        _ => Pointer { version: pack.version.clone(), before: old.as_ref().map(|p| p.version.clone()), left: old.as_ref().and_then(|p| p.left.clone()).filter(|l| *l != pack.version) },
    };
    if old.as_ref() != Some(&new) {
        point(dw, &new)?;
    }
    let wired = wire::on(project, dw)?;
    tidy(dw);
    let back = new.before.map_or("拿掉：dw rollback --off".to_string(), |b| format!("退回 {b}：dw rollback"));
    Ok(format!("DW_SWITCH: OK {}｜已經開著的對話用完舊版，新的對話用這一版｜{wired}｜{back}", pack.version))
}

pub fn rollback(dw: &Path) -> Result<String, String> {
    let _lock = lock(dw)?;
    let now = pointer(dw)?;
    let Some(before) = now.before.clone() else { return Err("沒有前一版可以退；要整個拿掉用 dw rollback --off".into()) };
    let list = kept_listing(dw, &before)?;
    if let Some(bad) = damaged(&home(dw, &before), &list).first() {
        return Err(format!("前一版 {before} 少了或壞了 {bad}，不能退；先跑 dw doctor --repair"));
    }
    point(dw, &Pointer { version: before.clone(), before: Some(now.version.clone()), left: Some(now.version.clone()) })?;
    Ok(format!("DW_ROLLBACK: OK {before}｜所有對話都離開 {}，包含已經開著的", now.version))
}

/// What killed switches and old conversations left. Nothing of a version that is in place.
fn tidy(dw: &Path) {
    let old = |p: &Path, days: u64| fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > days * 86400));
    let list = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    for path in list(dw.join("versions")).filter(|p| p.extension().is_some_and(|e| e == "part")) {
        let _ = fs::remove_dir_all(path); // the lock is ours: nobody is filling one
    }
    for path in list(dw.join("sessions")).chain(list(dw.join("told"))).filter(|p| old(p, PIN_DAYS)) {
        let _ = fs::remove_file(path);
    }
    for path in list(dw.to_path_buf()).chain(list(dw.join("spare"))).filter(|p| p.extension().is_some_and(|e| e == "tmp") && old(p, 1)) {
        let _ = fs::remove_file(path);
    }
}

pub fn describe(dw: &Path) -> String {
    match pointer(dw) {
        Ok(p) => format!("專案用 {}｜前一版 {}{}", p.version, p.before.as_deref().unwrap_or("沒有"), p.left.map(|l| format!("｜退回時離開了 {l}")).unwrap_or_default()),
        Err(why) => format!("專案沒有用 dw：{why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(version_name("6.2.0+cld.12").as_deref(), Some("6.2.0+cld.12"));
        for bad in ["", "..", ".x", "a/b", "a\\b", "a b", "a\"b", "%x%", "-"] {
            assert_eq!(version_name(bad), None, "{bad}");
        }
        assert_eq!(safe_name("0a1b-2"), "0a1b-2");
        assert_ne!(safe_name("A"), safe_name("a"));
        assert!(!safe_name("../x").contains('/'));
    }

    #[test]
    fn a_conversation_keeps_its_version_until_it_is_left() {
        let dw = std::env::temp_dir().join(format!("dw_pin_{}", std::process::id()));
        let p = |v: &str, left: Option<&str>| Pointer { version: v.into(), before: None, left: left.map(str::to_string) };
        assert_eq!(version_for(&dw, "s1", &p("1", None)), "1");
        assert_eq!(version_for(&dw, "s1", &p("2", None)), "1");
        assert_eq!(version_for(&dw, "s2", &p("2", None)), "2");
        assert_eq!(version_for(&dw, "s2", &p("1", Some("2"))), "1");
        assert_eq!(version_for(&dw, "", &p("2", None)), "2");
        fs::remove_dir_all(&dw).unwrap();
    }

    #[test]
    fn the_pointer() {
        let dw = std::env::temp_dir().join(format!("dw_ptr_{}", std::process::id()));
        assert!(pointer(&dw).is_err());
        let p = Pointer { version: "2".into(), before: Some("1".into()), left: None };
        point(&dw, &p).unwrap();
        assert_eq!(pointer(&dw).unwrap(), p);
        fs::write(dw.join("current"), "").unwrap();
        assert!(pointer(&dw).is_err());
        fs::write(dw.join("current"), [0u8, 255, 7]).unwrap();
        assert!(pointer(&dw).is_err());
        fs::remove_dir_all(&dw).unwrap();
    }
}
