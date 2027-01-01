//! The settings of the platforms: the hooks 6.2.0 wrote, each one turned into a call of the starter; and back.
//! DIRECTOR/dw/checks-<platform>.json keeps, under a short name, what each hook ran ({tools}, {adapters}: of the version that counts) and how it stood there.
use crate::platform::{ALL, Agy, Cdx, Cld, Dsh, Platform, parse};
use crate::store::{put, put_if_other};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DSH_KEY: &str = "hook.dw-dsh-push.command";

fn book(dw: &Path, platform: Platform) -> PathBuf {
    dw.join(format!("checks-{}.json", platform.name()))
}

/// The settings file as it stood before dw changed it.
fn kept(dw: &Path, platform: Platform, settings: &Path) -> PathBuf {
    let name = settings.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    dw.join("before").join(format!("{}-{name}", platform.name()))
}

/// The list of checks: the one in DIRECTOR/dw, or its copy in spare/ when that one is gone or cannot be read.
fn read_book(dw: &Path, platform: Platform) -> Option<Map<String, Value>> {
    let path = book(dw, platform);
    let spare = dw.join("spare").join(path.file_name()?);
    [path, spare].iter().find_map(|p| parse(&fs::read(p).ok()?)?.as_object().cloned().filter(|o| !o.is_empty()))
}

fn checks(dw: &Path, platform: Platform) -> Map<String, Value> {
    read_book(dw, platform).unwrap_or_default()
}

fn keep_book(dw: &Path, platform: Platform, all: &Map<String, Value>) -> Result<(), String> {
    let (path, text) = (book(dw, platform), written(&Value::Object(all.clone())));
    put_if_other(&dw.join("spare").join(path.file_name().unwrap_or_default()), &text)?;
    put_if_other(&path, &text)
}

/// Writes whichever of the two lists is gone from the other one.
pub fn mend(dw: &Path) -> Result<(), String> {
    known(dw).iter().try_for_each(|(platform, all)| keep_book(dw, *platform, all))
}

/// Both lists are there and the same.
pub fn twice(dw: &Path, platform: Platform) -> bool {
    let path = book(dw, platform);
    let spare = path.file_name().map(|n| fs::read(dw.join("spare").join(n)).ok());
    fs::read(&path).is_ok_and(|b| Some(Some(b)) == spare)
}

/// The words the check NAME runs.
pub fn check(dw: &Path, platform: Platform, name: &str) -> Result<Vec<String>, String> {
    let all = read_book(dw, platform).ok_or_else(|| format!("檢查表 {} 和備份都讀不到或壞了", book(dw, platform).display()))?;
    let argv = all.get(name).and_then(|c| c.get("argv")).and_then(Value::as_array).ok_or_else(|| format!("檢查表裡沒有 {name}"))?;
    Ok(argv.iter().filter_map(|w| w.as_str().map(str::to_string)).collect())
}

/// The platforms this project has hooks of dw for, with their checks.
pub fn known(dw: &Path) -> Vec<(Platform, Map<String, Value>)> {
    ALL.into_iter().map(|p| (p, checks(dw, p))).filter(|(_, c)| !c.is_empty()).collect()
}

pub fn settings(platform: Platform, project: &Path) -> Vec<PathBuf> {
    let names: &[&str] = match platform {
        Cld => &[".claude/settings.local.json", ".claude/settings.json"],
        Cdx => &[".codex/hooks.json"],
        Agy => &[".agents/hooks.json"],
        Dsh => &[],
    };
    names.iter().map(|n| project.join(n)).filter(|p| p.is_file()).collect()
}

/// The words of a hook command as 6.2.0 writes it: "..", '..' ('' inside is one '), plain words; a & in front is PowerShell's.
fn words(line: &str) -> Vec<String> {
    let (mut all, mut word, mut have, mut quote) = (Vec::new(), String::new(), false, None);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q && q == '\'' && chars.peek() == Some(&q) => {
                chars.next();
                word.push(q);
            }
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => (quote, have) = (Some(c), true),
            None if c.is_whitespace() => {
                if have || !word.is_empty() {
                    all.push(std::mem::take(&mut word));
                }
                have = false;
            }
            None => word.push(c),
        }
    }
    if have || !word.is_empty() {
        all.push(word);
    }
    if all.first().is_some_and(|w| w == "&") {
        all.remove(0);
    }
    all
}

/// ARGV with the folders of DW as {tools} and {adapters}; None when it names neither: a hook of somebody else.
fn ours(argv: &[String], project: &Path, director: &Path) -> Option<Vec<String>> {
    let flat = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let same = |a: &str, b: &str| if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b };
    let (whole, short) = (flat(director), director.strip_prefix(project).map(flat).unwrap_or_default());
    let mut hit = false;
    let turn = |w: &String| {
        let text = w.replace('\\', "/");
        for root in [&whole, &short] {
            for part in ["tools", "adapters"] {
                let head = format!("{root}/{part}");
                let Some(rest) = (!root.is_empty()).then(|| text.get(head.len()..)).flatten() else { continue };
                if text.get(..head.len()).is_some_and(|t| same(t, &head)) && (rest.is_empty() || rest.starts_with('/')) {
                    hit = true;
                    return format!("{{{part}}}{rest}");
                }
            }
        }
        w.clone()
    };
    let out = argv.iter().map(turn).collect();
    hit.then_some(out)
}

/// The starter as each platform runs it: the one in DIRECTOR/dw, and the one in spare/ when that is gone.
fn hook(platform: Platform, was: &Value, dw: &Path, gate: bool, name: &str) -> Value {
    let kind = if gate { "gate" } else { "other" };
    let (cmd, sh) = (dw.join("guard.cmd"), dw.join("guard.sh"));
    let (cmd2, sh2) = (dw.join("spare").join("guard.cmd"), dw.join("spare").join("guard.sh"));
    let [cmd, cmd2, sh, sh2] = [cmd, cmd2, sh, sh2].map(|p| p.to_string_lossy().into_owned());
    let quoted = |p: &str| p.replace('\'', "'\\''");
    let what = format!("{} {kind} {name}", platform.name());
    let posix = format!("g='{}'; [ -f \"$g\" ] || g='{}'; sh \"$g\" {what}", quoted(&sh), quoted(&sh2));
    let mut new = was.as_object().cloned().unwrap_or_default();
    let mut set = |key: &str, v: Value| {
        new.insert(key.into(), v);
    };
    match platform {
        Cld if cfg!(windows) => {
            // no shell of its own: Claude Code starts cmd.exe with these words
            // (if .. else, never "a & if not exist ..": cmd then ends with 0 and a stop would be lost)
            let p = platform.name();
            let args = ["/d", "/c", "if", "exist", &cmd, "(", "call", &cmd, p, kind, name, ")", "else", "call", &cmd2, p, kind, name];
            set("command", json!("cmd.exe"));
            set("args", json!(args));
        }
        Cdx if cfg!(windows) => {
            let ps = |p: &str| p.replace('\'', "''");
            let line = format!("$g='{}'; if (-not (Test-Path -LiteralPath $g)) {{ $g='{}' }}; & $g {what}; exit $LASTEXITCODE", ps(&cmd), ps(&cmd2));
            set("command", json!(line));
            set("commandWindows", json!(line));
        }
        Agy => {
            let deny = json!({"decision": "deny", "reason": "DW cannot start"}).to_string();
            let line = if cfg!(windows) { format!("(if exist \"{cmd}\" (call \"{cmd}\" {what}) else call \"{cmd2}\" {what})") } else { posix };
            let tail = if !gate { String::new() } else if cfg!(windows) { format!(" || echo {deny}") } else { format!(" || echo '{deny}'") };
            set("command", json!(line + &tail));
        }
        Dsh => set("command", json!(format!("[ -z \"$DSH_SESSION_ID\" ] || sh \"$([ ! -f '{}' ] && echo '{}' || echo '{}')\" {what}", quoted(&sh), quoted(&sh2), quoted(&sh)))),
        _ => set("command", json!(posix)),
    }
    Value::Object(new)
}

/// Every hook of a settings file, at any depth: {"type": "command", "command": ..} below the name of its event.
fn each(v: &mut Value, event: &str, f: &mut dyn FnMut(&str, &mut Value)) {
    match v {
        Value::Object(o) if o.get("command").is_some_and(Value::is_string) => f(event, v),
        Value::Object(o) => o.iter_mut().for_each(|(k, v)| {
            let moment = k.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            each(v, if moment { k } else { event }, f);
        }),
        Value::Array(a) => a.iter_mut().for_each(|v| each(v, event, f)),
        _ => {}
    }
}

fn written(data: &Value) -> Vec<u8> {
    (serde_json::to_string_pretty(data).unwrap_or_default() + "\n").into_bytes()
}

fn add(book: &mut Map<String, Value>, event: &str, argv: Vec<String>, was: &Value) -> String {
    let entry = json!({"argv": argv, "was": was});
    if let Some((name, _)) = book.iter().find(|(n, e)| n.starts_with(&format!("{event}-")) && **e == entry) {
        return name.clone(); // a switch that was cut off has written it before
    }
    let name = (1..).map(|n| format!("{event}-{n}")).find(|n| !book.contains_key(n)).unwrap_or_default();
    book.insert(name.clone(), entry);
    name
}

fn git(project: &Path, args: &[&str]) -> Option<String> {
    let done = Command::new("git").arg("-C").arg(project).args(args).output().ok()?;
    done.status.success().then(|| String::from_utf8_lossy(&done.stdout).trim().to_string())
}

/// Turns what 6.2.0 wired into calls of the starter. The list of checks is written before the settings that name them.
pub fn on(project: &Path, dw: &Path) -> Result<String, String> {
    let director = dw.parent().unwrap_or(dw);
    let path = dw.to_string_lossy();
    if cfg!(windows) && (path.contains(['&', '%', '^', '!', ';', ',', '=']) || path.contains(['(', ')']) && !path.contains(' ')) {
        return Err(format!("{path} 有 Windows 的 cmd 讀不對的字（& % ^ ! ; , = 或沒有空格的路徑裡有括號），所以沒有接掛鉤；原本的掛鉤照舊"));
    }
    let mut told = Vec::new();
    for platform in ALL {
        let mut book_now = checks(dw, platform);
        let (mut count, mut changed) = (0, Vec::new());
        for path in settings(platform, project) {
            let text = fs::read(&path).map_err(|e| format!("{}：{e}", path.display()))?;
            let mut data = parse(&text).ok_or_else(|| format!("{} 讀不懂，沒有動它", path.display()))?;
            let before = data.clone();
            each(&mut data, "", &mut |event, h| {
                let line = h.get("command").and_then(Value::as_str).unwrap_or("");
                let mut argv = words(line);
                argv.extend(h.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)));
                if let Some(argv) = ours(&argv, project, director) {
                    let name = add(&mut book_now, event, argv, h);
                    *h = hook(platform, h, dw, event == "PreToolUse", &name);
                    count += 1;
                }
            });
            if data != before {
                changed.push((path, text, data));
            }
        }
        if platform == Dsh {
            if let Some(was) = git(project, &["config", "--local", "--get", DSH_KEY]) {
                let python = was.rsplit_once("|| ").and_then(|(_, t)| t.split_once(" -I ")).map(|(p, _)| p.trim_matches('\'').to_string());
                if let Some(python) = python.filter(|_| was.contains("dsh_push_check.py")) {
                    let argv = [&python, "-I", "-X", "utf8", "{adapters}/deepseek/dsh_push_check.py", "hook"].map(str::to_string).to_vec();
                    let name = add(&mut book_now, "push", argv, &json!({"command": was}));
                    let guard = [&python, "-I", "-X", "utf8", "{adapters}/deepseek/dsh_guard.py"].map(str::to_string).to_vec();
                    book_now.entry("guard").or_insert(json!({"argv": guard}));
                    keep_book(dw, platform, &book_now)?;
                    let line = hook(platform, &json!({}), dw, true, &name);
                    let line = line.get("command").and_then(Value::as_str).unwrap_or("").to_string();
                    git(project, &["config", "--local", DSH_KEY, &line]).ok_or("git config 寫不進去，推送前的檢查照舊")?;
                    count += 1;
                }
            }
        } else if !changed.is_empty() {
            keep_book(dw, platform, &book_now)?;
            for (path, text, data) in changed {
                put(&kept(dw, platform, &path), &text)?;
                put(&path, &written(&data))?;
            }
        }
        if count > 0 {
            told.push(format!("{} 接了 {count} 條", platform.name()));
        }
    }
    Ok(if told.is_empty() { "掛鉤沒有要改的".into() } else { told.join("、") })
}

/// Is this hook one of ours? Its name in the list of checks.
fn name_in(h: &Value, platform: Platform) -> Option<String> {
    let mut all = h.get("command").and_then(Value::as_str).unwrap_or("").to_string();
    for a in h.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        all = all + " " + a;
    }
    let at = ["gate", "other"].iter().find_map(|k| all.find(&format!(" {} {k} ", platform.name())))?;
    let name = all.get(at..)?.split([' ', ';', '"', '\'', ')', '(']).filter(|w| !w.is_empty()).nth(2)?;
    (all.contains("guard.cmd") || all.contains("guard.sh")).then(|| name.to_string())
}

/// The names of the checks the settings of this platform really call.
pub fn called(platform: Platform, project: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    if platform == Dsh {
        let line = git(project, &["config", "--local", "--get", DSH_KEY]).unwrap_or_default();
        names.extend(name_in(&json!({"command": line}), platform));
    }
    for path in settings(platform, project) {
        let mut data = fs::read(&path).ok().and_then(|b| parse(&b)).ok_or_else(|| format!("{} 讀不懂：平台會當成沒有任何掛鉤，DW 全部沒有在查", path.display()))?;
        each(&mut data, "", &mut |_, h| names.extend(name_in(h, platform)));
    }
    Ok(names)
}

/// The hooks as they were before dw. What the user changed beside them since then stays.
pub fn off(project: &Path, dw: &Path) -> Result<String, String> {
    let mut count = 0;
    for platform in ALL {
        let book = checks(dw, platform);
        let was = |name: String| book.get(&name).and_then(|c| c.get("was")).cloned();
        if platform == Dsh {
            let name = called(platform, project)?.into_iter().next();
            if let Some(line) = name.and_then(was).as_ref().and_then(|w| w.get("command")).and_then(Value::as_str) {
                git(project, &["config", "--local", DSH_KEY, line]).ok_or("git config 寫不進去")?;
                count += 1;
            }
            continue;
        }
        for path in settings(platform, project) {
            let Some(mut data) = fs::read(&path).ok().and_then(|b| parse(&b)) else { continue };
            let before = data.clone();
            each(&mut data, "", &mut |_, h| {
                if let Some(old) = name_in(h, platform).and_then(was) {
                    *h = old;
                    count += 1;
                }
            });
            if data != before {
                // nothing else has changed since: the very bytes the user had, in his order
                let kept = fs::read(kept(dw, platform, &path)).ok().filter(|b| parse(b).as_ref() == Some(&data));
                put(&path, &kept.unwrap_or_else(|| written(&data)))?;
            }
        }
    }
    if count == 0 { Err("設定裡沒有 dw 的掛鉤".into()) } else { Ok(format!("DW_ROLLBACK: OFF 換回 {count} 條原本的掛鉤；DIRECTOR/dw 還留著，要再用就跑 dw switch")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hooks_of_6_2_0_there_and_back() {
        let root = std::env::temp_dir().join(format!("dw_wire_{} 專案", std::process::id()));
        let (director, dw) = (root.join("DIRECTOR"), root.join("DIRECTOR/dw"));
        fs::create_dir_all(root.join(".claude")).unwrap();
        fs::create_dir_all(root.join(".agents")).unwrap();
        let d = director.to_string_lossy().replace('\\', "/");
        let cld = json!({"model": "x", "hooks": {"PreToolUse": [
            {"matcher": "*", "hooks": [{"type": "command", "command": format!("\"/usr/bin/python3\" -I \"{d}/tools/safe_hook_guard.py\" --config \"{d}/director_work.json\""), "onFailure": "block"}]},
            {"matcher": "Bash", "hooks": [{"type": "command", "command": "somebody else.sh"}]}]}});
        let agy = json!({"dw": {"Stop": [{"type": "command", "command": "python -B DIRECTOR/adapters/antigravity/agy_hook_bridge.py stop-check"}]}});
        fs::write(root.join(".claude/settings.local.json"), written(&cld)).unwrap();
        fs::write(root.join(".agents/hooks.json"), written(&agy)).unwrap();
        assert_eq!(on(&root, &dw).unwrap(), "cld 接了 1 條、agy 接了 1 條");
        assert_eq!(check(&dw, Cld, "PreToolUse-1").unwrap(), ["/usr/bin/python3", "-I", "{tools}/safe_hook_guard.py", "--config", &format!("{d}/director_work.json")]);
        assert_eq!(check(&dw, Agy, "Stop-1").unwrap()[2], "{adapters}/antigravity/agy_hook_bridge.py");
        assert_eq!(called(Cld, &root).unwrap(), ["PreToolUse-1"]);
        assert_eq!(called(Agy, &root).unwrap(), ["Stop-1"]);
        assert_eq!(on(&root, &dw).unwrap(), "掛鉤沒有要改的");
        off(&root, &dw).unwrap();
        for (path, was) in [(".claude/settings.local.json", cld), (".agents/hooks.json", agy)] {
            assert_eq!(fs::read(root.join(path)).unwrap(), written(&was), "byte for byte");
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_words_of_powershell() {
        assert_eq!(words("& 'D\\a b\\python.exe' '-I' 'it''s'"), ["D\\a b\\python.exe", "-I", "it's"]);
    }
}
