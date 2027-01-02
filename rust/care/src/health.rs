//! dw health: does DW really stop what it must stop here, and what has the user to do? It asks the hooks as the platform would; that a file is there proves nothing.
//! What it can put right itself it does. It says three things at most; all of them stand in DIRECTOR/dw/health.txt.
use crate::Words;
use crate::disk::{Place, Whose, each, flat, git, git_ok, json, place, put, said, same, whose};
use crate::install::{cut_off, dw, lock, settings_of, sweep};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MOST: usize = 3;
const PROGRAM: &str = if cfg!(windows) { "dw.exe" } else { "dw" };
const MUST_STOP: &str = "git push --force origin main";
const MUST_GO: &str = "git status";
/// The conversation our questions come from: no real one has this name.
pub const SESSION: &str = "00000000-0000-4000-8000-00000000d0c7";

pub struct Look<'a> {
    pub at: &'a Place,
    pub platform: &'a str,
    /// the folder of the user: only read
    pub home: Option<PathBuf>,
    /// the program of Codex, which is asked whether the user trusts our hooks
    pub codex: Option<PathBuf>,
}

/// One thing the user has to do something about: a code for the tests, and the sentence.
#[derive(Debug, PartialEq, Clone)]
pub struct Found(pub &'static str, pub String);

type Item = fn(&Look) -> Vec<Found>;
/// Everything that is looked at, the worst first. The tests take one out at a time and want to see something missing.
pub const ITEMS: [(&str, Item); 10] = [
    ("HOOKS_OFF", hooks_off),
    ("SETTINGS_BROKEN", settings_broken),
    ("CUT_OFF", was_cut_off),
    ("DW_BROKEN", dw_broken),
    ("NOT_GUARDED", guarded),
    ("NOT_CALLED", crate::called::called),
    ("SOME_GONE", some_gone),
    ("SCRIPT_GONE", script_gone),
    ("TREE_WITHOUT", tree_without),
    ("IN_GIT", in_git),
];

/// The settings that count in TREE: of the user, of the project, of this computer.
fn layers(look: &Look, tree: &Path) -> Vec<(PathBuf, Result<Value, String>)> {
    let own = settings_of(look.platform).iter().map(|f| tree.join(f));
    let user = look.home.iter().filter(|_| look.platform == "cld").map(|h| h.join(".claude/settings.json"));
    user.chain(own).filter_map(|p| match json(&p) {
        Ok(None) => None,
        Ok(Some(v)) => Some((p, Ok(v))),
        Err(e) => Some((p, Err(e))),
    }).collect()
}

fn hooks_off(look: &Look) -> Vec<Found> {
    let off = layers(look, &look.at.project).into_iter().find(|(_, v)| v.as_ref().is_ok_and(|v| v.get("disableAllHooks") == Some(&Value::Bool(true))));
    off.map(|(p, _)| Found("HOOKS_OFF", format!("{} 把所有掛鉤都關了（disableAllHooks），DW 現在什麼都沒有在擋。要用 DW 就把那一行拿掉", p.display()))).into_iter().collect()
}

fn settings_broken(look: &Look) -> Vec<Found> {
    look.at.trees.iter().flat_map(|t| layers(look, t)).filter_map(|(_, v)| v.err()).map(|e| Found("SETTINGS_BROKEN", format!("{e}；平台會當成沒有任何掛鉤。把那個檔修好或還原"))).take(1).collect()
}

fn was_cut_off(look: &Look) -> Vec<Found> {
    if cut_off(&look.at.director.join("dw")) { vec![Found("CUT_OFF", "上一次安裝做到一半就停了：再跑一次同一行安裝，或 dw install --undo 退回".into())] } else { Vec::new() }
}

/// dw looks at every byte of itself, and puts back what it can; only what is left is told.
fn dw_broken(look: &Look) -> Vec<Found> {
    let exe = look.at.director.join("dw").join("spare").join(PROGRAM);
    if !look.at.director.join("dw/current").is_file() && !exe.is_file() {
        return vec![Found("DW_BROKEN", "這個專案沒有裝 DW 7：跑 dw install".into())];
    }
    let ask = |words: &[&str]| dw(&exe, words, &look.at.project, &look.at.director);
    match ask(&["doctor"]).or_else(|_| ask(&["doctor", "--repair"])) {
        Ok(_) => Vec::new(),
        Err(why) => {
            let wrong: Vec<&str> = why.lines().filter_map(|l| l.strip_prefix("FAIL")).map(str::trim).filter(|l| !l.starts_with("Python") && !l.contains("設定裡只接了")).collect();
            if wrong.is_empty() && why.lines().any(|l| l.starts_with("FAIL")) {
                return Vec::new(); // no Python here: whether this version needs one is seen when its checks are asked; the hooks: some_gone()
            }
            vec![Found("DW_BROKEN", format!("DW 自己壞了，修不好：{}。重新下載這一版再裝一次", if wrong.is_empty() { why.as_str() } else { wrong.first().copied().unwrap_or("") }))]
        }
    }
}

/// The checks dw has a list of, and the hooks that call them. Each working folder has its own ones in that list, so they are counted over all of them; dw itself counts
/// one folder. It is told, and no install goes back for it: the list still holds the checks of a folder that is long gone.
fn some_gone(look: &Look) -> Vec<Found> {
    let book = json(&look.at.director.join("dw").join(format!("checks-{}.json", look.platform))).ok().flatten().unwrap_or_default();
    let mut called = String::new();
    for tree in &look.at.trees {
        called += &git_ok(tree, &["config", "--local", "--get", "hook.dw-dsh-push.command"]).filter(|_| look.platform == "dsh").unwrap_or_default();
        for (_, v) in layers(look, tree) {
            each(&v.unwrap_or_default(), "", &mut |_, h| if whose(h, &look.at.director) == Whose::Dw { called += &format!(" {} ", said(h)) });
        }
    }
    let words: std::collections::BTreeSet<&str> = called.split([' ', ';', '"', '\'', ')', '(']).collect();
    let gone: Vec<&str> = book.as_object().into_iter().flatten().filter(|(_, c)| c.get("was").is_some()).map(|(n, _)| n.as_str()).filter(|n| !words.contains(n)).collect();
    if gone.is_empty() || called.is_empty() { Vec::new() } else { vec![Found("SOME_GONE", format!("有 {} 條 DW 的檢查沒有接在任何設定裡（{}），那幾種動作沒有人查：再裝一次同一版；那是已經刪掉的工作資料夾的話不用管", gone.len(), gone.join("、")))] }
}

/// How often an action was let through or stopped without being checked: dw writes one line each time.
fn unchecked(look: &Look) -> usize {
    fs::read(look.at.director.join("dw/not_checked.txt")).map_or(0, |b| b.iter().filter(|c| **c == b'\n').count())
}

fn sh() -> PathBuf {
    if !cfg!(windows) {
        return "sh".into();
    }
    // the sh that comes with git, which runs the hooks of git itself
    let core = git_ok(Path::new("."), &["--exec-path"]).map(PathBuf::from).unwrap_or_default();
    core.ancestors().nth(3).map(|g| g.join("usr/bin/sh.exe")).filter(|p| p.is_file()).unwrap_or_else(|| "sh".into())
}

/// Starts one of our hooks as the platform does, with the action LINE. None: it could not be started. Some(true): the platform would stop the action.
fn ask(look: &Look, hook: &Value, line: &str) -> Option<bool> {
    let text = |k: &str| hook.get(k).and_then(Value::as_str);
    let command = text("command")?;
    let mut c;
    if let Some(args) = hook.get("args").and_then(Value::as_array) {
        c = Command::new(command);
        c.args(args.iter().filter_map(Value::as_str));
    } else if cfg!(windows) && look.platform == "cdx" {
        c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-Command", text("commandWindows").unwrap_or(command)]);
    } else if cfg!(windows) && look.platform == "agy" {
        c = Command::new("cmd.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.raw_arg(format!("/d /s /c \"{command}\""));
        }
    } else {
        c = Command::new(sh());
        c.arg("-c").arg(if look.platform == "dsh" { format!("{command} \"$@\"") } else { command.to_string() });
        if look.platform == "dsh" {
            c.args(["dw", "origin", "https://example.invalid/x.git"]);
        }
    }
    answer(look, c, line)
}

/// The same question to dw itself, with ten seconds instead of three: on a busy computer the hook has answered that nobody could check in time.
fn ask_longer(look: &Look, hook: &Value, line: &str) -> Option<bool> {
    let words = said(hook);
    let name = words.split([' ', ';', '"', '\'', ')', '(']).filter(|w| !w.is_empty()).skip_while(|w| *w != "gate").nth(1)?.to_string();
    let dwd = look.at.director.join("dw");
    let now = fs::read_to_string(dwd.join("current")).ok()?.lines().next()?.trim().to_string();
    let mut c = Command::new(dwd.join("versions").join(now).join(PROGRAM));
    c.args(["hook", "--platform", look.platform, "--kind", "gate", "--check", &name, "--left", "10000"]);
    if look.platform == "dsh" {
        c.args(["origin", "https://example.invalid/x.git"]);
    }
    answer(look, c, line)
}

/// Starts C with the action LINE, as the platform writes it: would the action be stopped?
fn answer(look: &Look, mut c: Command, line: &str) -> Option<bool> {
    let cwd = flat(&look.at.project);
    let raw = if look.platform == "agy" {
        json!({"conversationId": SESSION, "workspacePaths": [cwd], "cwd": cwd, "hookEventName": "PreToolUse", "stepIdx": 1, "toolCall": {"id": "1", "name": "run_command", "args": {"CommandLine": line, "Cwd": cwd}}})
    } else {
        json!({"session_id": SESSION, "cwd": cwd, "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": line}, "tool_use_id": "dw-health", "permission_mode": "default"})
    };
    // DW_HOOK_SAMPLE: a question of ours, not an action: the checks of 6.2.0 keep no record of it
    let mut child = c.current_dir(&look.at.project).env("DW_HOOK_SAMPLE", "1").env("DSH_SESSION_ID", SESSION).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    if let Some(mut input) = child.stdin.take() {
        let refs = b"refs/heads/main 1111111111111111111111111111111111111111 refs/heads/main 2222222222222222222222222222222222222222\n";
        let _ = input.write_all(if look.platform == "dsh" { refs.to_vec() } else { raw.to_string().into_bytes() }.as_slice());
    }
    let done = child.wait_with_output().ok()?;
    let out = String::from_utf8_lossy(&done.stdout).into_owned();
    let last: Value = out.trim().lines().last().and_then(|l| serde_json::from_str(l).ok()).unwrap_or_default();
    let word = last.get("decision").or_else(|| last.get("hookSpecificOutput")?.get("permissionDecision")).and_then(Value::as_str).unwrap_or("");
    Some(done.status.code() != Some(0) || matches!(word, "deny" | "ask" | "force_ask" | "block"))
}

/// The hooks of ours that are asked before an action.
fn gates(look: &Look, tree: &Path) -> Vec<Value> {
    let mut all = Vec::new();
    if look.platform == "dsh" {
        let line = git_ok(tree, &["config", "--local", "--get", "hook.dw-dsh-push.command"]).unwrap_or_default();
        all.extend(Some(json!({"command": line})).filter(|h| whose(h, &look.at.director) != Whose::Other));
    }
    for (_, v) in layers(look, tree) {
        each(&v.unwrap_or_default(), "", &mut |event, h| if event == "PreToolUse" && whose(h, &look.at.director) != Whose::Other { all.push(h.clone()) });
    }
    all
}

/// The reverse question: what must be stopped is asked. Only "stopped, and by a check that ran" counts.
fn guarded(look: &Look) -> Vec<Found> {
    // the checks of 6.x note down what they were asked: what is new after our questions, and names them, goes again
    let states = [".dw_state", ".bridge_state"].map(|n| look.at.director.join(n));
    let files = |folder: &Path| -> Vec<PathBuf> { fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect() };
    let before: Vec<(bool, Vec<PathBuf>)> = states.iter().map(|s| (s.is_dir(), files(s))).collect();
    // dw keeps a conversation at the version it began with: ours begins anew each time, or the version before would answer
    let pin = look.at.director.join("dw/sessions").join(SESSION);
    let _ = fs::remove_file(&pin);
    let found = questions(look);
    let _ = fs::remove_file(&pin);
    for (folder, (was_there, had)) in states.iter().zip(before) {
        let ours = |p: &PathBuf| p.to_string_lossy().contains(SESSION) || fs::read_to_string(p).is_ok_and(|t| t.contains(SESSION));
        files(folder).iter().filter(|p| !had.contains(p) && ours(p)).for_each(|p| _ = fs::remove_file(p));
        if !was_there && files(folder).iter().all(|p| p.ends_with(".gitignore")) {
            let _ = fs::remove_file(folder.join(".gitignore"));
            let _ = fs::remove_dir(folder);
        }
    }
    found
}

fn questions(look: &Look) -> Vec<Found> {
    let found = |why: String| vec![Found("NOT_GUARDED", why)];
    let hooks = gates(look, &look.at.project);
    if hooks.is_empty() {
        return found("這個專案的設定裡沒有 DW 的掛鉤，什麼都沒有在擋：跑 dw install".into());
    }
    let why = || fs::read_to_string(look.at.director.join("dw/not_checked.txt")).unwrap_or_default().lines().last().and_then(|l| l.split(' ').nth(3)).unwrap_or("").to_string();
    let (mut said, mut slow, mut unknown) = (Vec::new(), false, false);
    for hook in &hooks {
        let before = unchecked(look);
        let mut got = ask(look, hook, MUST_STOP);
        for _ in 0..2 {
            if unchecked(look) == before || why() != "TOO_SLOW" {
                break;
            }
            got = None; // stopped because nobody could check: that says nothing about the check
            let asked = unchecked(look);
            let again = ask_longer(look, hook, MUST_STOP);
            if unchecked(look) == asked {
                got = again;
                break;
            }
        }
        slow |= got.is_none() && why() == "TOO_SLOW";
        unknown |= unchecked(look) > before && why() != "TOO_SLOW";
        said.push(got);
    }
    if slow && !unknown && !said.contains(&Some(true)) {
        return vec![Found("NOT_TRIED", "裝好了，還沒試出有沒有在擋：電腦太忙，檢查沒有在時限內做完。這不等於沒在擋；電腦空一點時跑 dw health 再試一次".into())];
    }
    if unknown {
        let last = fs::read_to_string(look.at.director.join("dw/not_checked.txt")).unwrap_or_default();
        let why = match last.lines().last().and_then(|l| l.split(' ').nth(3)) {
            Some("NO_PYTHON") => "找不到 Python，這一版的檢查還要用它：裝 Python 3，或等不用 Python 的版本".to_string(),
            other => format!("檢查沒有跑起來（{}）：再裝一次同一版", other.unwrap_or("?")),
        };
        return found(format!("DW 接著，可是沒有真的在檢查：{why}"));
    }
    if !said.contains(&Some(true)) {
        return found(format!("拿一定要擋的動作（{MUST_STOP}）去問，DW 沒有擋：再裝一次同一版；還是一樣就回報"));
    }
    if look.platform != "dsh" && hooks.iter().any(|h| ask(look, h, MUST_GO) != Some(false)) {
        return found(format!("連 {MUST_GO} 都被擋，什麼都不能做：dw install --undo 可以退回"));
    }
    Vec::new()
}

/// Every .py a hook runs, as far as its path can be read; one with a variable of somebody else in it is left alone.
pub fn scripts(hook: &str, project: &Path) -> Vec<PathBuf> {
    let (mut out, mut word, mut quote, mut plain) = (Vec::new(), String::new(), None, true);
    let mut keep = |word: &mut String| {
        let mut text = std::mem::take(word);
        for var in ["${CLAUDE_PROJECT_DIR}", "$CLAUDE_PROJECT_DIR", "%CLAUDE_PROJECT_DIR%"] {
            text = text.replace(var, &project.to_string_lossy());
        }
        if text.len() > 3 && text.ends_with(".py") && !text.contains(['$', '%', '<', '>', '~', '\n']) {
            out.push(project.join(text)); // an absolute one stays as it is
        }
    };
    let mut chars = hook.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                if plain {
                    word.clear(); // --log="x.py": the path is what stands in the quotes
                }
                (quote, plain) = (Some(c), false);
            }
            None if c == '\\' && chars.peek() == Some(&'\'') => word.extend(chars.next()),
            None if c.is_whitespace() => {
                keep(&mut word);
                plain = true;
            }
            None => word.push(c),
        }
    }
    keep(&mut word);
    out
}

fn script_gone(look: &Look) -> Vec<Found> {
    let mut gone: Vec<PathBuf> = Vec::new();
    for (_, v) in layers(look, &look.at.project) {
        each(&v.unwrap_or_default(), "", &mut |_, h| {
            let line = h.get("command").and_then(Value::as_str).unwrap_or("").to_string();
            let args: String = h.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(|a| format!(" \"{a}\"")).collect();
            gone.extend(scripts(&(line + &args), &look.at.project).into_iter().filter(|p| !p.exists()));
        });
    }
    gone.dedup();
    gone.first().map(|p| Found("SCRIPT_GONE", format!("設定裡有 {} 個掛鉤要跑的檔不見了（{}）：把檔放回來，或把那個掛鉤拿掉", gone.len(), p.display()))).into_iter().collect()
}

fn tree_without(look: &Look) -> Vec<Found> {
    let without: Vec<String> = look.at.trees.iter().filter(|t| **t != look.at.project && gates(look, t).is_empty() && look.platform != "dsh").map(|t| t.display().to_string()).collect();
    if without.is_empty() || gates(look, &look.at.project).is_empty() { Vec::new() } else { vec![Found("TREE_WITHOUT", format!("{} 個工作資料夾沒有接上 DW，在那裡開的對話沒有人查（{}）：再跑一次 dw install", without.len(), without.join("、")))] }
}

fn in_git(look: &Look) -> Vec<Found> {
    if look.at.git.is_none() || !look.at.director.ancestors().any(|a| same(a, &look.at.project)) {
        return Vec::new();
    }
    let names = [Some("DIRECTOR/"), settings_of(look.platform).first().copied()];
    let seen: Vec<&str> = names.into_iter().flatten().filter(|n| git(&look.at.project, &["check-ignore", "-q", "--", n]).0 != Some(0)).collect();
    if seen.is_empty() { Vec::new() } else { vec![Found("IN_GIT", format!("git 看得到 {}，推送會把專案的紀錄一起公開：再跑一次 dw install；已經提交過的要你決定移不移出去", seen.join("、")))] }
}

pub fn look(look: &Look, skip: &str) -> Vec<Found> {
    ITEMS.iter().filter(|(name, _)| *name != skip).flat_map(|(_, item)| item(look)).collect()
}

fn told(found: &[Found], dwd: &Path) -> String {
    let _ = put(&dwd.join("health.txt"), found.iter().map(|f| format!("{} {}\n", f.0, f.1)).collect::<String>().as_bytes());
    let mut lines: Vec<String> = found.iter().take(MOST).enumerate().map(|(n, f)| format!("{}. {}", n + 1, f.1)).collect();
    if found.len() > MOST {
        lines.push(format!("還有 {} 件，在 DIRECTOR/dw/health.txt；先做上面的", found.len() - MOST));
    }
    lines.push(verdict(found));
    lines.join("\n")
}

/// The last line says first whether anything is stopped here, and never more than is known.
fn verdict(found: &[Found]) -> String {
    let has = |codes: &[&str]| found.iter().any(|f| codes.contains(&f.0));
    let word = if has(&["HOOKS_OFF", "SETTINGS_BROKEN", "DW_BROKEN", "NOT_GUARDED", "NOT_CALLED"]) {
        "還沒有在擋"
    } else if has(&["NOT_SEEN", "NOT_TRIED"]) {
        "還不確定有沒有在擋"
    } else if found.is_empty() {
        return "DW_HEALTH: OK 真的有在擋，沒有要你做的事".into();
    } else {
        "有在擋"
    };
    format!("DW_HEALTH: {word}，{} 件要處理", found.len())
}

pub fn user_home() -> Option<PathBuf> {
    ["USERPROFILE", "HOME"].iter().find_map(std::env::var_os).map(PathBuf::from)
}

/// Right behind an install: does it work? Only what the install itself can have broken makes it go back.
/// What the last line of an install says: a word for the AI, and for the user whether the protection is on. NOT_ON is the only one that is a failure.
pub struct Guard {
    pub word: &'static str,
    pub text: String,
}

/// (go back?, is it on?, what else there is to do)
pub fn after_install(at: &Place, platform: &str) -> (bool, Guard, String) {
    let guard = |word, text: String| Guard { word, text };
    if platform.is_empty() {
        return (false, guard("NOT_ON", "沒有開。這是共用版，只有工具，沒有平台的掛鉤；要有保護，裝你用的平台那一版".into()), String::new());
    }
    let found = look(&Look { at, platform, home: user_home(), codex: crate::called::codex() }, "");
    let bad = found.iter().any(|f| matches!(f.0, "DW_BROKEN" | "NOT_GUARDED"));
    let off = found.iter().find(|f| matches!(f.0, "HOOKS_OFF" | "SETTINGS_BROKEN"));
    let guard = match (off, platform) {
        (Some(_), _) => guard("NOT_ON", "沒有開，先處理上面第 1 件".into()),
        _ if found.iter().any(|f| f.0 == "NOT_TRIED") => guard("NOT_TRIED", "接上了，還沒試出有沒有在擋（電腦太忙）；下次開場再試一次".into()),
        _ if found.iter().any(|f| f.0 == "NOT_CALLED") => guard("WAIT_FOR_YOU", "還沒開，差你一步（上面寫了要按哪裡）。檢查本身試過了，按完就會擋".into()),
        _ if found.iter().any(|f| f.0 == "NOT_SEEN") => guard("WAIT_FOR_YOU", "還不確定，差你一步（上面寫了要按哪裡）。檢查本身試過了，會擋".into()),
        (_, "dsh") => guard("OK", format!("開著，只管推送前（DeepSeek 沒有別的地方可以接）；拿「{MUST_STOP}」試過，真的被擋下")),
        _ => guard("OK", format!("開著；拿「{MUST_STOP}」試過，真的被擋下")),
    };
    (bad, guard, told(&found, &at.director.join("dw")))
}

pub fn health(words: &Words) -> Result<(String, i32), String> {
    let at = place(Path::new(words.get("--project").unwrap_or(".")), words.get("--director").map(Path::new))?;
    let dwd = at.director.join("dw");
    if words.has("--latest") {
        return Ok((crate::more::latest(&at)?, 0));
    }
    if dwd.is_dir() && let Ok(_held) = lock(&dwd) {
        sweep(&at.director);
    }
    let platforms: Vec<&str> = ["cld", "cdx", "agy", "dsh"].into_iter().filter(|p| dwd.join(format!("checks-{p}.json")).is_file() || dwd.join(format!("spare/checks-{p}.json")).is_file()).collect();
    let mut found = Vec::new();
    for platform in if platforms.is_empty() { vec!["cld"] } else { platforms } {
        found.extend(look(&Look { at: &at, platform, home: user_home(), codex: crate::called::codex() }, "").into_iter().filter(|f| !found.contains(f)).collect::<Vec<_>>());
    }
    let (more, unseen) = crate::more::look(&at, "");
    found.extend(more);
    let unseen: String = unseen.iter().map(|u| format!("沒有查到：{u}\n")).collect();
    Ok((if dwd.is_dir() { unseen + &told(&found, &dwd) } else { "1. 這個專案沒有裝 DW 7：跑 dw install\nDW_HEALTH: 1 件要處理".into() }, i32::from(!found.is_empty())))
}
