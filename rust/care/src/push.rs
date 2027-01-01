//! The check before a push where git is older than 2.54: it runs no hooks from its settings, so a file in .git/hooks calls the line that stands there. What the project had
//! in that place runs first and counts as before. Ubuntu 24.04 and the git of Apple are older.
use crate::called::listed;
use crate::disk::{git, git_ok, read, why};
use crate::install::Journal;
use std::fs;
use std::path::{Path, PathBuf};

const MARK: &str = "# dw: this git runs no hooks from its settings (2.54 does), so this file calls the one that stands there";
const HIS: &str = "pre-push.before-dw";

fn text() -> Vec<u8> {
    format!("#!/bin/sh\n{MARK}\nrefs=$(cat)\nrefs() {{ [ -z \"$refs\" ] || printf '%s\\n' \"$refs\"; }}\nhis=$(dirname \"$0\")/{HIS}\nif [ -x \"$his\" ]; then refs | \"$his\" \"$@\" || exit $?; fi\n\
        line=$(git config --get hook.dw-dsh-push.command) || exit 0\n[ \"$(git config --type=bool --get hook.dw-dsh-push.enabled)\" != false ] || exit 0\nrefs | sh -c \"$line \\\"\\$@\\\"\" dw \"$@\"\n").into_bytes()
}

/// Does this git run what stands in its settings? For the tests a debug build can be told that it does not.
pub fn from_settings(at: &Path) -> bool {
    if cfg!(debug_assertions) && std::env::var_os("DW_CARE_OLD_GIT").is_some() {
        return false;
    }
    let number = git(at, &["version"]).1; // git version 2.55.0.windows.3
    let mut part = number.split([' ', '.']).filter_map(|p| p.parse::<u32>().ok());
    (part.next().unwrap_or(0), part.next().unwrap_or(0)) >= (2, 54)
}

/// The file git looks for. None: the project keeps its hooks somewhere else (core.hooksPath), perhaps among its own files; that is not changed.
fn file(at: &Path) -> Option<PathBuf> {
    if git_ok(at, &["config", "--get", "core.hooksPath"]).is_some_and(|p| !p.is_empty()) {
        return None;
    }
    git_ok(at, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).map(|g| PathBuf::from(g).join("hooks/pre-push"))
}

fn ours(path: &Path) -> bool {
    read(path).ok().flatten().is_some_and(|b| String::from_utf8_lossy(&b).contains(MARK))
}

pub fn there(at: &Path) -> bool {
    file(at).is_some_and(|f| ours(&f))
}

/// Puts the file there where it is needed. Where it cannot be, health says so.
pub fn put_in(at: &Path, journal: &mut Journal) -> Result<(), String> {
    if from_settings(at) || listed(at) {
        return Ok(());
    }
    let Some(path) = file(at).filter(|f| !ours(f)) else { return Ok(()) };
    if let Some(his) = read(&path)? {
        let kept = path.with_file_name(HIS);
        journal.change(&kept, &his)?;
        let mode = fs::metadata(&path).map_err(|e| why(&path, e))?.permissions();
        fs::set_permissions(&kept, mode).map_err(|e| why(&kept, e))?;
    }
    journal.change(&path, &text())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(|e| why(&path, e))?;
    }
    Ok(())
}

/// What is still there when no note of the install is left.
pub fn take_out(at: &Path) -> Result<(), String> {
    let Some(path) = file(at).filter(|f| ours(f)) else { return Ok(()) };
    let his = path.with_file_name(HIS);
    if his.is_file() { fs::rename(&his, &path) } else { fs::remove_file(&path) }.map_err(|e| why(&path, e))
}
