//! What is asked of the machine: names of the environment, the home folder, git. Every answer is kept for one action.
#[allow(unused_imports)]
use crate::host::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type Links = Vec<(String, String)>;
type Asked = HashMap<(String, Vec<String>), Option<String>>;

#[derive(Default)]
struct Round {
    links: HashMap<String, Links>,
    asked: Asked,
    until: Option<Instant>,
}

thread_local! {
    static ROUND: RefCell<Round> = RefCell::default();
}

/// A new action: nothing of the last one counts any more.
pub fn start() {
    rules::budget::start(rules::budget::ACTION);
    ROUND.set(Round { until: Some(Instant::now() + 2 * GIT_WAIT), ..Round::default() });
}

pub fn env(name: &str) -> Option<String> {
    if name.is_empty() || name.contains(['=', '\0']) {
        return None;
    }
    crate::host::env(name)
}

pub fn home_dir() -> String {
    let named = if crate::host::WINDOWS { env("USERPROFILE").or_else(|| Some(env("HOMEDRIVE").unwrap_or_default() + &env("HOMEPATH")?)) } else { env("HOME") };
    named.unwrap_or_else(|| "~".into())
}

/// The links below a folder, looked up once.
pub fn linked(key: &str, look: impl FnOnce() -> Links) -> Links {
    if let Some(found) = ROUND.with_borrow(|r| r.links.get(key).cloned()) {
        return found;
    }
    let found = look();
    ROUND.with_borrow_mut(|r| r.links.insert(key.to_owned(), found.clone()));
    found
}

pub const GIT_WAIT: Duration = Duration::from_secs(10);

/// git gave no answer (too slow, or it could not start): not known, which is not the same as "there is none".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Silent;

/// What git says; None: it says no. The same question is asked once.
pub fn git(folder: &str, args: &[&str]) -> Result<Option<String>, Silent> {
    let question = (folder.to_owned(), args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>());
    let (known, until) = ROUND.with_borrow(|r| (r.asked.get(&question).cloned(), r.until));
    if let Some(said) = known {
        return Ok(said);
    }
    let end = until.map_or(Instant::now() + GIT_WAIT, |u| u.min(Instant::now() + GIT_WAIT));
    if Instant::now() >= end {
        return Err(Silent);
    }
    if folder.contains('\0') || args.iter().any(|a| a.contains('\0')) {
        return Ok(None);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let said = crate::host::git(folder, args).map_err(|_| Silent)?;
        let said = said.strip_prefix('0').map(|t| rules::py::strip(&t.replace("\r\n", "\n")).to_owned());
        ROUND.with_borrow_mut(|r| r.asked.insert(question, said.clone()));
        Ok(said)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
    let mut run = Command::new("git");
    run.args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C", folder]).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = quiet(&mut run).spawn().map_err(|_| Silent)?;
    let Some(mut pipe) = child.stdout.take() else { return Err(Silent) };
    let reads = std::thread::spawn(move || {
        let mut all = vec![];
        pipe.read_to_end(&mut all).map(|_| all)
    });
    let done = loop {
        match child.try_wait() {
            Ok(Some(done)) => break done,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(1)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Silent);
            }
        }
    };
    let text = reads.join().ok().and_then(Result::ok).ok_or(Silent)?;
    let said = done.success().then(|| rules::py::strip(&String::from_utf8_lossy(&text).replace("\r\n", "\n")).to_owned());
    ROUND.with_borrow_mut(|r| r.asked.insert(question, said.clone()));
    Ok(said)
    }
}

#[cfg(windows)]
fn quiet(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt as _;
    c.creation_flags(0x0800_0000) // no window
}

#[cfg(not(windows))]
fn quiet(c: &mut Command) -> &mut Command {
    c
}

/// The top of the work tree, and the git folder all its work trees share; read from the files, git is not started.
pub fn git_folders(from: &str) -> (Option<String>, Option<String>) {
    let here = crate::paths::real(from);
    for top in crate::host::Path::new(&here).ancestors() {
        let (mark, named) = (top.join(".git"), Some(top.to_string_lossy().into_owned()));
        if mark.is_dir() {
            return (named, Some(mark.to_string_lossy().into_owned()));
        }
        if !mark.is_file() {
            continue;
        }
        let Some(own) = crate::host::fs::read(&mark).ok().and_then(|t| String::from_utf8_lossy(&t).trim().split_once(':').map(|(_, to)| top.join(to.trim()))) else { return (named, None) };
        let shared = crate::host::fs::read_to_string(own.join("commondir")).map_or(own.clone(), |t| own.join(t.trim()));
        return (named, Some(crate::paths::real(&shared.to_string_lossy())));
    }
    (None, None)
}
