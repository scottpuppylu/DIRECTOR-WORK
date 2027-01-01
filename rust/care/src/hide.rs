//! Keeps what belongs to this computer out of git: a line in the exclude file all working folders share, and DIRECTOR/.gitignore.
//! Without it the records of a project get committed. Called by dw install; dw install --hide adds one more.
use crate::disk::{git, git_ok, put, read, same};
use std::path::{Path, PathBuf};

const HEAD: &str = "# DW bootstrap_repo: local-only files (all worktrees of this repo)\n"; // the words of 6.x: written once, also after an upgrade

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ok,
    Done,
    Todo,
    Fail,
}

pub struct Row {
    pub state: State,
    pub what: String,
    pub why: String,
}

impl Row {
    pub fn line(&self) -> String {
        format!("{} {}：{}", match self.state { State::Ok => "OK  ", State::Done => "DONE", State::Todo => "TODO", State::Fail => "FAIL" }, self.what, self.why)
    }
}

/// (the line for the exclude file, the path git is asked about) of what somebody gave.
fn entry(given: &str, repo: &Path) -> Result<(String, String), String> {
    let text = given.trim();
    if text.is_empty() || text.contains(['\n', '\r']) || text.starts_with(['!', '#']) {
        return Err(format!("{given:?} 不是要藏的檔：不能是空的、不能超過一行、不能用 ! 或 # 開頭"));
    }
    let mut line = if cfg!(windows) { text.replace('\\', "/") } else { text.to_string() };
    let root = repo.to_string_lossy().replace('\\', "/");
    let drive = cfg!(windows) && (line.as_bytes().get(1..3) == Some(b":/") || line.starts_with("//"));
    // the same folder under another name: a link, a short name of Windows
    let other = if Path::new(&line).is_absolute() { Path::new(&line).ancestors().find(|a| same(a, repo)).and_then(|a| line.get(a.to_string_lossy().len()..)).map(str::to_string) } else { None };
    if drive || other.is_some() || format!("{line}/").starts_with(&format!("{}/", root.trim_end_matches('/'))) {
        let rest = line.get(..root.len()).filter(|head| if cfg!(windows) { head.eq_ignore_ascii_case(&root) } else { *head == root }).and_then(|_| line.get(root.len()..)).or(other.as_deref());
        line = rest.filter(|r| r.is_empty() || r.starts_with('/')).ok_or_else(|| format!("{given} 在專案外面，給專案裡的路徑"))?.to_string();
        if line.is_empty() {
            line = "/".into();
        }
    }
    let ask = line.trim_start_matches('/').to_string();
    if ask.is_empty() {
        return Err(format!("{given} 是整個專案"));
    }
    Ok((line, ask))
}

/// The entries every project has, the settings file of its platform, and what was ADDed. CHECK: only say what is left to do.
pub fn hide(repo: &Path, settings: &[&str], add: &[String], check: bool) -> Result<Vec<Row>, String> {
    let top = git_ok(repo, &["rev-parse", "--show-toplevel"]).filter(|t| !t.is_empty()).map(PathBuf::from).unwrap_or_else(|| repo.to_path_buf());
    let file = git_ok(&top, &["rev-parse", "--path-format=absolute", "--git-path", "info/exclude"]).map(PathBuf::from).ok_or_else(|| format!("{} 不在 git 裡", repo.display()))?;
    let mut want: Vec<(String, String, String)> = settings.iter().map(|s| (s.to_string(), s.to_string(), s.to_string())).collect();
    want.push(("DIRECTOR/".into(), "/DIRECTOR/".into(), "DIRECTOR/".into()));
    for given in add {
        let (line, ask) = entry(given, &top)?;
        want.push((line.clone(), line, ask));
    }
    let mut names = std::collections::BTreeSet::new();
    want.retain(|w| names.insert(w.0.clone()));
    let (mut rows, mut missing) = (Vec::new(), Vec::new());
    for (name, line, ask) in want {
        let mut tell = |state, why: &str| rows.push(Row { state, what: name.clone(), why: why.into() });
        match git(&top, &["check-ignore", "-q", "--", &ask]).0 {
            Some(0) => tell(State::Ok, "已經在 git 外面"),
            Some(1) if git(&top, &["ls-files", "--", &ask]).1.trim().is_empty() => missing.push((name, line, ask)),
            Some(1) => tell(State::Fail, "已經提交在 git 裡，光加一行藏不住；要不要移出去由使用者決定（git rm -r --cached）"),
            _ => tell(State::Fail, "git 沒有回答，什麼都沒寫"),
        }
    }
    if check {
        rows.extend(missing.into_iter().map(|(what, ..)| Row { state: State::Todo, what, why: format!("要加進 {}", file.display()) }));
    } else if !missing.is_empty() {
        let text = String::from_utf8_lossy(&read(&file)?.unwrap_or_default()).into_owned();
        let fresh: String = missing.iter().filter(|(_, line, _)| !text.lines().any(|l| l.trim() == line)).map(|(_, line, _)| format!("{line}\n")).collect();
        if !fresh.is_empty() {
            let gap = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
            put(&file, format!("{text}{gap}{}{fresh}", if text.contains(HEAD) { "" } else { HEAD }).as_bytes())?;
        }
        for (what, _, ask) in missing {
            let fine = git(&top, &["check-ignore", "-q", "--", &ask]).0 == Some(0);
            rows.push(Row { state: if fine { State::Done } else { State::Fail }, what, why: if fine { "加好了，git 也說看不到它了" } else { "加了，可是 git 還是看得到它" }.into() });
        }
    }
    let own = top.join("DIRECTOR/.gitignore"); // after a fresh clone the exclude file is not there, this one is
    if own.parent().is_some_and(Path::is_dir) && own.symlink_metadata().is_err() && !rows.iter().any(|r| r.state == State::Fail && r.what == "DIRECTOR/") {
        if !check {
            put(&own, b"*\n")?;
        }
        rows.push(Row { state: if check { State::Todo } else { State::Done }, what: "DIRECTOR/.gitignore".into(), why: "寫 *，這個資料夾自己就不會進 git".into() });
    }
    Ok(rows)
}
