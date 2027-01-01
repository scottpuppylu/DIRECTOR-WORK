//! What is said, once. Block 2 makes this the only way out for every word; here only what the shell itself has to say.
use crate::store::safe_name;
use std::fs::{self, OpenOptions};
use std::path::Path;

/// guard.cmd / guard.sh make this folder when no dw starts (mkdir: one of them is the first): they said it, and it is over as soon as one answers again.
const STARTER_TOLD: &str = "told_cannot_start";

/// True for the first one who asks for this thing in this conversation, also when several ask at once.
pub fn first(dw: &Path, session: &str, thing: &str) -> bool {
    let folder = dw.join("told");
    let _ = fs::create_dir_all(&folder);
    match OpenOptions::new().write(true).create_new(true).open(folder.join(format!("{}.{thing}", safe_name(session)))) {
        Ok(_) => true,
        Err(e) => e.kind() != std::io::ErrorKind::AlreadyExists, // it cannot be kept: rather twice than never
    }
}

/// "It works again", for the one call that finds the note of the starter.
pub fn works_again(dw: &Path) -> Option<String> {
    let note = dw.join(STARTER_TOLD);
    if fs::remove_dir(&note).is_err() {
        return None;
    }
    Some(format!("DW 恢復了，現在照常檢查。沒查的動作到現在共 {} 個，時間在 DIRECTOR/dw/not_checked.txt。", crate::facts::count(dw)))
}
