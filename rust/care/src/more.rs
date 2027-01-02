//! What dw health tells when everything is guarded: nothing here makes an install go back. Each one is something the user or the AI can do now.
use crate::disk::{Place, git, git_ok, json, read};
use crate::health::Found;
use crate::install::WINDOW;
use crate::{tidy, when};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// (what there is to do, what could not be looked at and why)
type Seen = (Vec<Found>, Vec<String>);
type Item = fn(&Place, &Value) -> Seen;
pub const ITEMS: [(&str, Item); 6] = [("OWN_CHECKS", own_checks), ("CONFIG_WRONG", config_wrong), ("NO_HEADER", no_header), ("RUNS_OUT", runs_out), ("CLASH", clash), ("TOO_LONG", too_long)];

pub fn look(at: &Place, skip: &str) -> Seen {
    let conf = match json(&at.director.join("director_work.json")) {
        Ok(c) => c.unwrap_or_default(),
        Err(why) => return (vec![Found("CONFIG_BROKEN", format!("{why} 在修好之前，專案自己的設定都不算數"))], Vec::new()),
    };
    let mut all: Seen = Default::default();
    for (_, item) in ITEMS.iter().filter(|(name, _)| *name != skip) {
        let (found, unseen) = item(at, &conf);
        all.0.extend(found);
        all.1.extend(unseen);
    }
    all
}

/// A value of director_work.json the install or dw itself would not take.
fn config_wrong(_: &Place, conf: &Value) -> Seen {
    let wrong = |what: String| vec![Found("CONFIG_WRONG", format!("director_work.json 的 {what}：改好再跑一次 dw install"))];
    let found = if !conf.is_object() && !conf.is_null() {
        wrong("整個檔要是一個 { }".into())
    } else if let Some(w) = conf.get("window").filter(|w| !w.is_null() && !w.as_u64().is_some_and(|n| WINDOW.contains(&n))) {
        wrong(format!("window 是 {w}，要寫 {} 到 {} 的整數", WINDOW.start(), WINDOW.end()))
    } else if let Some(r) = conf.get("resume").filter(|r| !r.is_object() || ["max_bytes", "max_line_bytes", "keep_recent"].iter().any(|k| r.get(k).is_some_and(|v| v.as_u64().unwrap_or(0) == 0))) {
        wrong(format!("resume 是 {r}，三個上限都要寫大於 0 的整數"))
    } else {
        Vec::new()
    };
    (found, Vec::new())
}

/// Checks the project has written itself (DIRECTOR/tools/local_checks, 6.x ran them). No part of 7 runs them yet: said every time, never left out in silence.
fn own_checks(at: &Place, _: &Value) -> Seen {
    let all = std::fs::read_dir(at.director.join("tools/local_checks")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    let mut all: Vec<String> = all.filter(|n| n.ends_with(".py") && !n.starts_with('_')).collect();
    all.sort();
    (Vec::new(), if all.is_empty() { all } else { vec![format!("專案自己寫的檢查（DIRECTOR/tools/local_checks：{}）：DW 7 還不會跑它們，要自己跑", all.join("、"))] })
}

/// The next one reads the first four lines of RESUME_STATE.md and nothing else when he is in a hurry.
fn no_header(at: &Place, _: &Value) -> Seen {
    let bytes = match read(&at.director.join("RESUME_STATE.md")) {
        Ok(b) => b.unwrap_or_default(),
        Err(why) => return (Vec::new(), vec![why]),
    };
    let text = String::from_utf8_lossy(&bytes);
    let gone: Vec<&str> = ["PROGRESS:", "DOING:", "NEXT_STEP:", "COMMS:"].into_iter().zip(text.trim_start_matches('\u{feff}').lines().chain(std::iter::repeat(""))).filter(|(k, l)| !l.starts_with(k)).map(|(k, _)| k.trim_end_matches(':')).collect();
    let found = if gone.is_empty() || text.trim().is_empty() { Vec::new() } else { vec![Found("NO_HEADER", format!("RESUME_STATE.md 最上面四行要依序是 PROGRESS、DOING、NEXT_STEP、COMMS，現在 {} 不在該在的那一行：換人接手會看不到做到哪", gone.join("、")))] };
    (found, Vec::new())
}

fn too_long(at: &Place, conf: &Value) -> Seen {
    match tidy::sizes(at, &tidy::limits(conf)) {
        Ok((_, long)) if long.is_empty() => Seen::default(),
        Ok((_, long)) => (vec![Found("TOO_LONG", format!("{}，每次開場都要讀一遍：跑 dw tidy 看哪幾段可以搬走", long.join("；")))], Vec::new()),
        Err(why) => (Vec::new(), vec![format!("開場要讀的檔多長：{why}")]),
    }
}

/// Licences and trials of other tools, in director_work.json: "licenses": [{"tool": .., "license": .., "expires": "2027-01-31"}].
fn runs_out(at: &Place, conf: &Value) -> Seen {
    let mut out = Seen::default();
    let today = when::now() + when::zone(&at.project).unwrap_or(0) * 60;
    for row in conf.get("licenses").and_then(Value::as_array).into_iter().flatten() {
        let word = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("").trim();
        let name = if word("license").is_empty() { word("tool") } else { word("license") };
        match tidy::day_in(word("expires")).and_then(|(y, m, d)| when::days(y, m, d)).map(|d| d - today.div_euclid(86400)) {
            None => out.1.push(format!("「{name}」哪一天到期：licenses 裡的 expires 要寫成 2027-01-31")),
            Some(left) if left < 0 => out.0.push(Found("RUNS_OUT", format!("「{name}」{} 已經到期：要用的話先續，不用就把那一列拿掉", word("expires")))),
            Some(left) if left < 3 => out.0.push(Found("RUNS_OUT", format!("「{name}」{} 到期，剩 {left} 天：要用它做的事先做", word("expires")))),
            Some(_) => {}
        }
    }
    out
}

/// A branch that does not go together with what is there, or with another branch of a working folder: (branch, with whom, files).
pub type Clash = (String, String, Vec<String>);

/// Tries it in git alone: no file, no branch and nothing in the store of the project changes.
pub fn clashes(at: &Place) -> Result<Vec<Clash>, String> {
    let list = git_ok(&at.project, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let head = git_ok(&at.project, &["rev-parse", "HEAD"]).unwrap_or_default();
    // whose work is not in yet; the folder we stand in is one of them or the trunk
    let trunk = list.lines().find_map(|l| l.strip_prefix("branch refs/heads/")).unwrap_or("").to_string();
    let branches: Vec<String> = list.lines().filter_map(|l| l.strip_prefix("branch refs/heads/")).filter(|b| *b != trunk).map(str::to_string).collect();
    if branches.is_empty() || head.is_empty() || trunk.is_empty() {
        return Ok(Vec::new());
    }
    let store = git_ok(&at.project, &["rev-parse", "--path-format=absolute", "--git-path", "objects"]).unwrap_or_default();
    let own = std::env::temp_dir().join(format!("dw-try-{}-{}", std::process::id(), head.get(..8).unwrap_or("")));
    std::fs::create_dir_all(&own).map_err(|e| format!("{}：{e}", own.display()))?;
    let all = try_all(&at.project, &store, &own, &trunk, &branches);
    let _ = std::fs::remove_dir_all(&own);
    all
}

fn try_all(at: &Path, store: &str, own: &PathBuf, trunk: &str, branches: &[String]) -> Result<Vec<Clash>, String> {
    let ask = |args: &[&str]| -> Result<(i32, String), String> {
        let mut c = Command::new("git");
        c.arg("-C").arg(at).args(["-c", "core.quotepath=off", "-c", "user.name=dw-try", "-c", "user.email=dw-try@example.invalid"]).args(args).stdin(Stdio::null());
        let done = c.env("GIT_OBJECT_DIRECTORY", own).env("GIT_ALTERNATE_OBJECT_DIRECTORIES", store).output().map_err(|e| e.to_string())?;
        let said = String::from_utf8_lossy(if done.status.code() == Some(0) || !done.stdout.is_empty() { &done.stdout } else { &done.stderr }).trim().to_string();
        Ok((done.status.code().unwrap_or(-1), said))
    };
    // Ok(Ok(tree)): they go together; Ok(Err(files)): they do not; Err: git could not try
    let merge = |a: &str, b: &str| -> Result<Result<String, Vec<String>>, String> {
        let (code, said) = ask(&["merge-tree", "--write-tree", "--name-only", "--no-messages", a, b])?;
        let mut rows = said.lines();
        match (code, rows.next()) {
            (0, Some(tree)) => Ok(Ok(tree.into())),
            (1, Some(_)) => Ok(Err(rows.map(str::to_string).collect())),
            _ => Err(said.lines().next().unwrap_or("git 沒有回答").to_string()),
        }
    };
    let (mut tip, mut went, mut out) = (ask(&["rev-parse", trunk])?.1, vec![trunk.to_string()], Vec::new());
    for branch in branches.iter().take(20).filter(|b| git(at, &["merge-base", "--is-ancestor", b, trunk]).0 == Some(1)) {
        match merge(&tip, branch)? {
            Ok(tree) => {
                tip = ask(&["commit-tree", &tree, "-p", &tip, "-p", branch, "-m", "try"])?.1;
                went.push(branch.clone());
            }
            Err(files) => {
                let mut with = Vec::new();
                for other in &went {
                    if merge(other, branch)?.is_err() {
                        with.push(other.clone());
                    }
                }
                out.push((branch.clone(), if with.is_empty() { went.join("、") } else { with.join("、") }, files));
            }
        }
    }
    Ok(out)
}

fn clash(at: &Place, _: &Value) -> Seen {
    match clashes(at) {
        Ok(all) => (all.iter().map(|(branch, with, files)| Found("CLASH", format!("分支 {branch} 和 {with} 改到同一個地方（{}{}），現在合不起來：先合一條，另一條照它改", files.iter().take(3).cloned().collect::<Vec<_>>().join("、"),
            if files.len() > 3 { format!(" 等 {} 個檔", files.len()) } else { String::new() }))).collect(), Vec::new()),
        Err(why) => (Vec::new(), vec![format!("各分支合不合得起來：{why}（要 git 2.38 以上）")]),
    }
}

/// Is there a newer version? Only when asked: it goes out to the page of this edition, which its own pack names.
pub fn latest(at: &Place) -> Result<String, String> {
    let dwd = at.director.join("dw");
    let now = read(&dwd.join("current"))?.map(|b| String::from_utf8_lossy(&b).lines().next().unwrap_or("").trim().to_string()).filter(|v| !v.is_empty()).ok_or("這個專案沒有裝 DW 7：跑 dw install")?;
    let repo = json(&dwd.join("versions").join(&now).join("tools/EDITION.json"))?.and_then(|e| e.get("repo")?.as_str().map(str::to_string)).ok_or("這一版沒有寫它是從哪裡來的")?;
    let tags = git_ok(&at.project, &["ls-remote", "--tags", "--refs", &repo]).ok_or_else(|| format!("問不到 {repo}：不知道有沒有新的版本（沒有網路，或那裡不通）"))?;
    let number = |v: &str| -> Option<[u64; 3]> {
        let base = v.split('+').next()?;
        let all: Vec<u64> = base.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?; // one to try first (7.0.0-rc.1) is none
        all.try_into().ok()
    };
    let newest = tags.lines().filter_map(|l| l.rsplit("refs/tags/v").next().filter(|_| l.contains("refs/tags/v"))).filter_map(|t| Some((number(t)?, t))).max();
    let have = now.split(['+', '-']).next().and_then(number);
    let first = now.split('+').next().is_some_and(|v| v.contains('-')); // 7.0.0 comes after 7.0.0-rc.1
    Ok(match newest {
        Some((n, name)) if have.is_none_or(|h| n > h || first && n == h) => format!("有新的版本 {name}（現在是 {now}）：{repo}/releases"),
        Some(_) => format!("現在的 {now} 就是最新的"),
        None => format!("{repo} 還沒有發過正式版"),
    })
}
