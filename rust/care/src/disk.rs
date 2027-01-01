//! Files, git and the settings of the platforms, as install and health both need them.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

pub fn why(path: &Path, e: std::io::Error) -> String {
    format!("{}：{e}", path.display())
}

pub fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A path as it is written in commands and settings.
pub fn flat(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Two names of one folder? /var and /private/var, RUNNER~1 and runneradmin, a link and where it leads, other capitals: the system is asked, not the letters.
pub fn same(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!((fs::metadata(a), fs::metadata(b)), (Ok(a), Ok(b)) if (a.dev(), a.ino()) == (b.dev(), b.ino()))
    }
    #[cfg(not(unix))]
    fs::canonicalize(a).ok().is_some_and(|a| fs::canonicalize(b).is_ok_and(|b| a == b))
}

/// The name git gives the folder once there is a git in it: no link, no short name of Windows.
fn real(path: PathBuf) -> PathBuf {
    let Ok(found) = fs::canonicalize(&path) else { return path };
    if !cfg!(windows) {
        return found;
    }
    match found.to_str().and_then(|t| t.strip_prefix(r"\\?\")) {
        Some(t) if t.as_bytes().get(1) == Some(&b':') => t.into(),
        _ => path, // a folder of the network, under the letter the user gave it
    }
}

/// For the test of an install that is killed: a debug build ends before its n-th change. A release build knows no such word.
pub fn step() {
    #[cfg(debug_assertions)]
    {
        use std::sync::atomic::{AtomicU32, Ordering};
        static DONE: AtomicU32 = AtomicU32::new(1);
        let n = DONE.fetch_add(1, Ordering::SeqCst);
        if std::env::var("DW_CARE_STOP_AT").is_ok_and(|at| at == n.to_string()) {
            std::process::exit(77);
        }
    }
}

/// A whole file by one rename: whoever stops in between leaves the old one.
pub fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let new = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    if let Some(up) = path.parent() {
        fs::create_dir_all(up).map_err(|e| why(up, e))?;
    }
    let mut file = fs::File::create(&new).map_err(|e| why(&new, e))?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|e| why(&new, e))?;
    drop(file);
    #[cfg(unix)]
    if let Ok(old) = fs::metadata(path) {
        fs::set_permissions(&new, old.permissions()).map_err(|e| why(&new, e))?; // settings only he may read stay so
    }
    step();
    for wait in 1..=20u64 {
        match fs::rename(&new, path) {
            Ok(()) => return Ok(()),
            Err(e) if wait == 20 => {
                let _ = fs::remove_file(&new);
                return Err(why(path, e));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10 * wait)), // somebody reads it at this moment (Windows)
        }
    }
    Ok(())
}

/// A file that is not there is None; one that cannot be read is an error, never "not there".
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(why(path, e)),
    }
}

pub fn json(path: &Path) -> Result<Option<Value>, String> {
    let Some(bytes) = read(path)? else { return Ok(None) };
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    if text.iter().all(u8::is_ascii_whitespace) {
        return Ok(None); // an empty file holds no settings
    }
    serde_json::from_slice(text).map(Some).map_err(|e| format!("{} 第 {} 行有一個地方寫壞了（多了註解、少了括號或逗號），沒有動它。要我先備份再修嗎？", flat(path), e.line()))
}

pub fn written(data: &Value) -> Vec<u8> {
    (serde_json::to_string_pretty(data).unwrap_or_default() + "\n").into_bytes()
}

/// (exit code, what it says); no code: git could not run.
pub fn git(at: &Path, args: &[&str]) -> (Option<i32>, String) {
    let done = Command::new("git").arg("-C").arg(at).args(args).stdin(Stdio::null()).output();
    done.map_or((None, String::new()), |o| (o.status.code(), String::from_utf8_lossy(&o.stdout).trim_end().to_string()))
}

pub fn git_ok(at: &Path, args: &[&str]) -> Option<String> {
    let (code, said) = git(at, args);
    (code == Some(0)).then_some(said)
}

/// The project, its DIRECTOR folder, and every working folder of its repository (the project itself last).
pub struct Place {
    pub project: PathBuf,
    pub director: PathBuf,
    pub trees: Vec<PathBuf>,
    /// the folder git shares between them; None: no git here
    pub git: Option<PathBuf>,
}

pub fn place(project: &Path, director: Option<&Path>) -> Result<Place, String> {
    let given = std::path::absolute(project).map_err(|e| why(project, e))?;
    if !given.is_dir() {
        return Err(format!("{} 不是資料夾", given.display()));
    }
    let project = git_ok(&given, &["rev-parse", "--show-toplevel"]).filter(|t| !t.is_empty()).map(PathBuf::from).unwrap_or_else(|| real(given));
    let director = match director {
        Some(d) => std::path::absolute(d).map_err(|e| why(d, e))?,
        None => project.join("DIRECTOR"),
    };
    let git = git_ok(&project, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).map(PathBuf::from);
    let mut trees: Vec<PathBuf> = git_ok(&project, &["worktree", "list", "--porcelain"]).unwrap_or_default().lines()
        .filter_map(|l| l.strip_prefix("worktree ")).map(PathBuf::from).filter(|t| t.is_dir() && !same(t, &project) && git_ok(t, &["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true")).collect();
    trees.push(project.clone());
    Ok(Place { project, director, trees, git })
}

/// Every hook of a settings file, at any depth: {"type": "command", "command": ..} below the name of its event.
pub fn each(v: &Value, event: &str, f: &mut dyn FnMut(&str, &Value)) {
    match v {
        Value::Object(o) if o.get("command").is_some_and(Value::is_string) => f(event, v),
        Value::Object(o) => o.iter().for_each(|(k, v)| {
            let moment = k.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            each(v, if moment { k } else { event }, f);
        }),
        Value::Array(a) => a.iter().for_each(|v| each(v, event, f)),
        _ => {}
    }
}

/// The words of a hook, with / in every path.
pub fn said(hook: &Value) -> String {
    let word = |k: &str| hook.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let args = hook.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    args.fold(word("command"), |all, a| all + " " + a).replace('\\', "/")
}

/// Whose hook: one that goes through dw, one of DW 6.x that names the folders of the DIRECTOR, or somebody else's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whose {
    Dw,
    Old,
    Other,
}

pub fn whose(hook: &Value, director: &Path) -> Whose {
    let mut text = said(hook);
    let project = flat(director.parent().unwrap_or(director));
    for name in ["\"$CLAUDE_PROJECT_DIR\"", "\"${CLAUDE_PROJECT_DIR}\"", "${CLAUDE_PROJECT_DIR}", "$env:CLAUDE_PROJECT_DIR", "$CLAUDE_PROJECT_DIR", "%CLAUDE_PROJECT_DIR%"] {
        text = text.replace(name, &project);
    }
    let below = |part: &str| ends_of(&text, part).iter().any(|head| written_so(head, director) || starts_of(head).any(|path| same(&Path::new(&project).join(path), director)));
    if below("/dw/guard.") {
        Whose::Dw
    } else if below("/tools/") || below("/adapters/") {
        Whose::Old
    } else {
        Whose::Other
    }
}

/// Would `dw switch` know this hook of DW 6.x and turn it into its own? It knows the two ways 6.2.0 writes the folder: the whole path, and DIRECTOR/ alone.
pub fn turns(hook: &Value, director: &Path) -> bool {
    let text = said(hook);
    ["/tools/", "/adapters/"].iter().any(|part| ends_of(&text, part).iter().any(|head| written_so(head, director)))
}

/// What stands before PART, each time it is there; capitals do not count where they do not for files.
fn ends_of<'a>(text: &'a str, part: &str) -> Vec<&'a str> {
    let like = if cfg!(any(windows, target_os = "macos")) { text.to_ascii_lowercase() } else { text.to_string() };
    like.match_indices(part).filter_map(|(n, _)| text.get(..n)).collect()
}

/// Every path HEAD can end with. Where one begins is not known: a path may hold blanks, and no quotes.
fn starts_of(head: &str) -> impl Iterator<Item = &str> {
    let begins = |c: char| c.is_whitespace() || "\"'=;(&|,".contains(c);
    head.char_indices().filter_map(move |(n, c)| if begins(c) { head.get(n + c.len_utf8()..) } else { None }).chain([head]).filter(|p| !p.is_empty() && !p.contains(['"', '\'']))
}

fn written_so(head: &str, director: &Path) -> bool {
    let whole = flat(director);
    let like = |a: &str, b: &str| if cfg!(windows) { a.to_lowercase() == b.to_lowercase() } else { a == b };
    starts_of(head).any(|path| like(path, &whole) || like(path, "DIRECTOR"))
}
