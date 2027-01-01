//! dw remove: takes DW out of a project. First the hooks, so that none ever leads nowhere, then the program. What the user wrote stays, and he is told where it is.
use crate::disk::{Place, Whose, git_ok, json, place, put, read, sha, whose, why, written};
use crate::install::{journals, lock, settings_of, strip, sweep, take_back};
use crate::{Words, disk};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// Everything DW itself keeps in DIRECTOR/dw. A name that is not here is somebody else's: it stays, and is told.
const OURS: [&str; 9] = ["versions", "sessions", "told", "spare", "stage", "install", "current", "before", "health.txt"];

fn ours(name: &str) -> bool {
    OURS.contains(&name) || ["guard.", "checks", "repair.", "not_checked.", "list"].iter().any(|s| name.starts_with(s)) || name.ends_with(".lock") || name.ends_with(".tmp") || name.ends_with(".txt")
}

/// How many hooks of DW there are, before anything is taken out.
fn hooks_of(at: &Place) -> Result<usize, String> {
    let mut count = 0;
    for tree in &at.trees {
        for file in ["cld", "cdx", "agy"].iter().flat_map(|p| settings_of(p)) {
            disk::each(&json(&tree.join(file))?.unwrap_or_default(), "", &mut |_, h| count += usize::from(whose(h, &at.director) != Whose::Other));
        }
    }
    let line = git_ok(&at.project, &["config", "--local", "--get", "hook.dw-dsh-push.command"]).unwrap_or_default();
    Ok(count + usize::from(whose(&json!({"command": line}), &at.director) != Whose::Other))
}

/// Every hook of DW, of 7 and of 6, out of every working folder.
fn unhook(at: &Place) -> Result<(), String> {
    let mut all = Vec::new();
    for tree in &at.trees {
        for path in ["cld", "cdx", "agy"].iter().flat_map(|p| settings_of(p)).map(|f| tree.join(f)) {
            let Some(data) = json(&path)? else { continue }; // one that cannot be read ends it here: its hooks would lead nowhere
            all.push((path, data));
        }
    }
    for (path, mut data) in all {
        let mut ours = 0;
        disk::each(&data, "", &mut |_, h| ours += usize::from(whose(h, &at.director) != Whose::Other));
        if ours > 0 {
            strip(&mut data, &at.director, &[Whose::Dw, Whose::Old]);
            put(&path, &written(&data))?;
        }
    }
    for tree in &at.trees {
        let line = git_ok(tree, &["config", "--local", "--get", "hook.dw-dsh-push.command"]).unwrap_or_default();
        if !line.is_empty() && whose(&json!({"command": line}), &at.director) != Whose::Other {
            git_ok(tree, &["config", "--local", "--remove-section", "hook.dw-dsh-push"]).ok_or("git config 改不了，DW 還在")?;
        }
    }
    Ok(())
}

/// The files DW 6 put in, by its own list: one that was changed since is not ours any more.
fn six(folder: &Path, told: &mut Vec<String>) -> Result<(), String> {
    let list = folder.join("INSTALL_MANIFEST.json");
    let Some(data) = json(&list)? else {
        if folder.is_dir() {
            told.push(format!("{} 是 6.x 放的，沒有清單可以對，留著沒動；它不會跑", folder.display()));
        }
        return Ok(());
    };
    let mut kept = 0;
    let mut folders = std::collections::BTreeSet::from([folder.to_path_buf()]);
    for row in data.get("files").and_then(Value::as_array).into_iter().flatten() {
        let word = |k: &str| row.get(k).and_then(Value::as_str);
        let (Some(name), Some(want)) = (word("path").filter(|n| !n.contains("..")), word("sha256")) else { continue };
        let path = folder.join(name);
        folders.extend(path.ancestors().skip(1).take_while(|a| a.starts_with(folder)).map(Path::to_path_buf));
        match read(&path)? {
            Some(b) if sha(&b) == want => fs::remove_file(&path).map_err(|e| why(&path, e))?,
            Some(_) => kept += 1,
            None => {}
        }
    }
    fs::remove_file(&list).map_err(|e| why(&list, e))?;
    folders.iter().rev().for_each(|f| _ = (fs::remove_dir_all(f.join("__pycache__")), fs::remove_dir(f)));
    if kept > 0 {
        told.push(format!("{} 有 {kept} 個檔改過，留著", folder.display()));
    }
    Ok(())
}

pub fn remove(words: &Words) -> Result<(String, i32), String> {
    let at = place(Path::new(words.get("--project").unwrap_or(".")), words.get("--director").map(Path::new))?;
    let dwd = at.director.join("dw");
    let six_has: Vec<PathBuf> = [at.director.join("tools")].into_iter().chain(fs::read_dir(at.director.join("adapters")).into_iter().flatten().flatten().map(|e| e.path())).filter(|p| p.is_dir()).collect();
    if !dwd.is_dir() && six_has.is_empty() {
        return Err("這個專案沒有裝 DW，沒有東西要移除".into());
    }
    if words.has("--dry-run") {
        return Ok((format!("  會拿掉：{} 個工作資料夾設定裡 DW 的掛鉤、{}\n  會留著：DIRECTOR/ 裡你寫過的紀錄、你自己的掛鉤\nDW_REMOVE: DRY_RUN 還沒有改任何東西", at.trees.len(), dwd.display()), 0));
    }
    let held = lock(&dwd)?;
    let hooks = hooks_of(&at)?;
    let mut told = Vec::new();
    // from the newest to the first: files nobody has touched since are gone or as they were, the others keep what the user did to them
    for journal in journals(&dwd).into_iter().rev() {
        match journal.and_then(|mut j| take_back(&mut j, &at.director)) {
            Ok(_) => {}
            Err(e) => told.push(e),
        }
    }
    unhook(&at)?;
    crate::push::take_out(&at.project)?;
    for folder in &six_has {
        six(folder, &mut told)?;
    }
    let _ = fs::remove_dir(at.director.join("adapters"));
    sweep(&at.director);
    drop(held);
    let mut left = Vec::new();
    for entry in fs::read_dir(&dwd).map_err(|e| why(&dwd, e))?.flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        if !ours(&name) {
            told.push(format!("{} 不是 DW 放的，留著", path.display()));
        } else if if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) }.is_err() {
            left.push(path);
        }
    }
    let _ = fs::remove_dir(&dwd);
    if !left.is_empty() {
        told.push(format!("{} 正在用，刪不掉；它已經沒有接著任何東西，關掉開著的對話後可以整個刪掉", left.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("、")));
    }
    let mut names: Vec<String> = fs::read_dir(&at.director).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != ".gitignore" && n != "dw").collect();
    names.sort();
    if names.is_empty() && !dwd.exists() {
        let _ = fs::remove_file(at.director.join(".gitignore"));
        let _ = fs::remove_dir(&at.director);
    }
    for tree in &at.trees {
        ["cld", "cdx", "agy"].iter().filter_map(|p| settings_of(p).first()).filter_map(|f| tree.join(f).parent().map(Path::to_path_buf)).for_each(|f| _ = fs::remove_dir(f)); // only an empty one goes
    }
    let records = if names.is_empty() { "你沒有寫過紀錄，DIRECTOR/ 也清掉了".into() } else { format!("你的紀錄都留著，在 {}：{}", at.director.display(), names.join("、")) };
    told.push(records);
    told.push(format!("DW_REMOVE: {}｜保護：關了，DW 不再擋任何動作（拿掉 {hooks} 條掛鉤）｜開著的對話要重開", if left.is_empty() { "OK" } else { "OK，剩下用著的檔" }));
    Ok((told.join("\n"), 0))
}
