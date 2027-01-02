//! That a check would stop something is half of it: does the platform call the check at all? Each platform has its own way not to, and says so in its own place.
use crate::disk::{Whose, flat, git, json, whose};
use crate::health::{Found, Look, SESSION};
use crate::push::{from_settings, there};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// codex as a terminal would find it; the app of Codex alone brings none.
pub fn codex() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["codex.exe", "codex.cmd"] } else { &["codex"] };
    std::env::split_paths(&std::env::var_os("PATH")?).flat_map(|p| names.iter().map(move |n| p.join(n))).find(|p| p.is_absolute() && p.is_file())
}

/// What Codex itself says about the hooks of these folders: it is only asked, nothing is trusted here. None: no answer.
fn hooks_of_codex(codex: &Path, trees: &[PathBuf], at: &Path) -> Option<Vec<Vec<Value>>> {
    let mut child = Command::new(codex).args(["app-server", "--listen", "stdio://"]).current_dir(at).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let (out, mut input) = (child.stdout.take()?, child.stdin.take()?);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(v) = serde_json::from_str::<Value>(&line).ok().filter(|v| v.get("id") == Some(&json!(2))) {
                let _ = tx.send(v);
                break;
            }
        }
    });
    let folders: Vec<String> = trees.iter().map(|t| flat(t)).collect();
    let asked = [json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "dw_health", "version": "1"}}}), json!({"method": "initialized"}),
        json!({"id": 2, "method": "hooks/list", "params": {"cwds": folders}})].iter().try_for_each(|m| writeln!(input, "{m}"));
    let said = asked.ok().and_then(|()| rx.recv_timeout(Duration::from_secs(15)).ok());
    drop(input); // it ends by itself when nobody speaks to it any more
    for _ in 0..40 {
        if child.try_wait().is_ok_and(|s| s.is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    let rows = said?.pointer("/result/data")?.as_array()?.iter().map(|r| r.get("hooks").and_then(Value::as_array).cloned()).collect::<Option<Vec<_>>>()?;
    (rows.len() == trees.len()).then_some(rows)
}

/// Has a real conversation asked dw something? dw keeps one small file for each. With two platforms in one project nobody can say whose it was.
fn seen(look: &Look) -> bool {
    let dw = look.at.director.join("dw");
    let alone = ["cld", "cdx", "agy", "dsh"].iter().filter(|p| dw.join(format!("checks-{p}.json")).is_file()).count() == 1;
    alone && fs::read_dir(dw.join("sessions")).into_iter().flatten().flatten().any(|e| e.file_name() != SESSION)
}

fn codex_trusts(look: &Look) -> Vec<Found> {
    let step = "打開 Codex，輸入 /hooks，看過 DW 的掛鉤再按信任";
    let Some(rows) = look.codex.as_deref().and_then(|c| hooks_of_codex(c, &look.at.trees, &look.at.project)) else {
        let text = format!("問不到 Codex 有沒有信任 DW 的掛鉤，所以不確定有沒有在擋：{step}。已經按過的話，在 Codex 做一個動作後再跑 dw health");
        return if seen(look) { Vec::new() } else { vec![Found("NOT_SEEN", text)] };
    };
    let state = |hooks: &Vec<Value>| {
        let ours: Vec<&Value> = hooks.iter().filter(|h| whose(h, &look.at.director) == Whose::Dw).collect();
        let on = |h: &&&Value| h.get("enabled") == Some(&Value::Bool(true)) && matches!(h.get("trustStatus").and_then(Value::as_str), Some("trusted" | "managed"));
        (ours.len(), ours.len() - ours.iter().filter(on).count())
    };
    let states: Vec<(usize, usize)> = rows.iter().map(state).collect();
    match states.last() {
        Some((0, _)) | None => vec![Found("NOT_CALLED", format!("還沒在擋：Codex 還沒有讀這個專案的掛鉤。打開 Codex，它問信不信任這個資料夾時選信任；再{}", step.trim_start_matches("打開 Codex，")))],
        Some((all, off)) if *off > 0 => vec![Found("NOT_CALLED", format!("還沒在擋：DW 的 {all} 條掛鉤有 {off} 條你還沒信任。{step}"))],
        _ => {
            let others = states.iter().filter(|(all, off)| *all == 0 || *off > 0).count();
            if others == 0 { Vec::new() } else { vec![Found("TREE_WITHOUT", format!("這個資料夾有在擋，另外 {others} 個工作資料夾還沒有：在那裡{step}"))] }
        }
    }
}

/// What an administrator has set for the whole computer goes before every setting of a project.
fn managed() -> Option<PathBuf> {
    if cfg!(windows) {
        Some(program_files(|name| std::env::var(name).ok())?.join("ClaudeCode/managed-settings.json"))
    } else if cfg!(target_os = "macos") {
        Some("/Library/Application Support/ClaudeCode/managed-settings.json".into())
    } else {
        Some("/etc/claude-code/managed-settings.json".into())
    }
}

/// Windows says where its programs are; where it does not, the usual folder on the drive it stands on. None: nobody says which drive that is, and it is not guessed.
fn program_files(says: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| says(name).filter(|v| !v.is_empty());
    set("ProgramW6432").or_else(|| set("ProgramFiles")).or_else(|| set("SystemDrive").map(|drive| format!("{drive}/Program Files"))).map(PathBuf::from)
}

fn managed_found(file: Option<PathBuf>) -> Vec<Found> {
    let Some(file) = file else {
        return vec![Found("NOT_SEEN", "找不到這台電腦的管理設定該在哪裡（Windows 沒有說程式放在哪個槽），所以不確定它有沒有關掉專案的掛鉤：開一個新的終端機視窗，再跑一次 dw health".into())];
    };
    managed_says_no(&file).into_iter().collect()
}

pub fn managed_says_no(file: &Path) -> Option<Found> {
    let all = json(file).ok().flatten()?;
    let word = ["allowManagedHooksOnly", "disableAllHooks"].into_iter().find(|k| all.get(*k) == Some(&Value::Bool(true)))?;
    Some(Found("HOOKS_OFF", format!("還沒在擋：這台電腦的管理設定不准專案自己的掛鉤（{} 的 {word}）。要用 DW，請管理這台電腦的人決定", flat(file))))
}

/// The groups of hooks.json can be switched off one by one.
fn group_off(look: &Look) -> Vec<Found> {
    let file = look.at.project.join(".agents/hooks.json");
    let all = json(&file).ok().flatten().unwrap_or_default();
    let off = all.as_object().into_iter().flatten().filter(|(_, g)| g.get("enabled") == Some(&Value::Bool(false))).find(|(_, g)| {
        let mut ours = false;
        crate::disk::each(g, "", &mut |_, h| ours |= whose(h, &look.at.director) == Whose::Dw);
        ours
    });
    off.map(|(name, _)| Found("HOOKS_OFF", format!("還沒在擋：{} 把「{name}」這組掛鉤關了（enabled: false）。要用 DW 就把那一行拿掉", flat(&file)))).into_iter().collect()
}

/// git itself says which checks it runs before a push, those of its settings included.
pub fn listed(at: &Path) -> bool {
    from_settings(at) && git(at, &["hook", "list", "pre-push"]).1.lines().any(|l| l.trim() == "dw-dsh-push")
}

/// git runs the check from its settings, or an older one from the file that calls it (push.rs); and only while it is not switched off.
fn git_calls(look: &Look) -> Vec<Found> {
    let at = &look.at.project;
    if git(at, &["config", "--type=bool", "--get", "hook.dw-dsh-push.enabled"]).1 == "false" {
        return vec![Found("HOOKS_OFF", "還沒在擋：git 的設定把推送前的檢查關了（hook.dw-dsh-push.enabled）。要用 DW 就把那一行拿掉".into())];
    }
    if listed(at) || there(at) {
        return Vec::new();
    }
    vec![Found("NOT_GUARDED", if from_settings(at) || git(at, &["config", "--get", "core.hooksPath"]).1.is_empty() {
        "沒有在擋：git 推送前不會叫 DW 的檢查。再裝一次同一版".into()
    } else {
        "沒有在擋：這個專案的 git 掛鉤放在別的地方（core.hooksPath），這台電腦的 git 又比 2.54 舊，推送前不會叫 DW 的檢查。把 git 換成 2.54 以上再裝一次".to_string()
    })]
}

pub fn called(look: &Look) -> Vec<Found> {
    if !look.at.director.join("dw/current").is_file() {
        return Vec::new(); // not installed: that is told already
    }
    match look.platform {
        "cdx" => codex_trusts(look),
        "cld" => managed_found(managed()),
        "dsh" => git_calls(look),
        _ => {
            let off = group_off(look);
            let text = "檢查本身會擋，可是還沒看到 Antigravity 來叫過它，所以不確定有沒有在擋：在 Antigravity 打開這個資料夾，問你信不信任時選信任，做一個動作後再跑 dw health";
            if off.is_empty() && !seen(look) { vec![Found("NOT_SEEN", text.into())] } else { off }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_an_administrator_writes() {
        let of = |all: &'static [(&str, &str)]| program_files(move |name| all.iter().find(|(n, _)| *n == name).map(|(_, v)| (*v).to_string()));
        assert_eq!(of(&[("ProgramW6432", "a"), ("ProgramFiles", "b"), ("SystemDrive", "d")]), Some("a".into()));
        assert_eq!(of(&[("ProgramW6432", ""), ("ProgramFiles", "b"), ("SystemDrive", "d")]), Some("b".into()));
        assert_eq!(of(&[("SystemDrive", "d")]), Some("d/Program Files".into()));
        assert_eq!(of(&[]), None);
        assert!(managed_found(None).first().is_some_and(|f| f.0 == "NOT_SEEN"), "a place nobody knows was not looked at");
    }
}
