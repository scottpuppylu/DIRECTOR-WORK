//! The whole way, with throw-away projects and a small program in place of Python: answers unchanged, a missing file, a hang, a switch that is killed,
//! the version of an open conversation, eight at once, and the starter when no dw starts.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // a test that ends here has failed
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

const DW: &str = env!("CARGO_BIN_EXE_dw");

fn fake() -> String {
    let name = if cfg!(windows) { "fake_check.exe" } else { "fake_check" };
    Path::new(DW).parent().unwrap().join("examples").join(name).to_string_lossy().replace('\\', "/")
}

struct Lab {
    root: PathBuf,
    dw: PathBuf,
}

impl Lab {
    /// The name has a blank and letters that are not ASCII: both break quoting first.
    fn new(name: &str) -> Lab {
        let root = std::env::temp_dir().join(format!("dw test {name} 專案 {}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("p/DIRECTOR")).unwrap();
        fs::create_dir_all(root.join("p/.claude")).unwrap();
        Lab { dw: root.join("p/DIRECTOR/dw"), root }
    }
    fn hooks(&self, what: &[&str]) {
        let d = self.root.join("p/DIRECTOR").to_string_lossy().replace('\\', "/");
        let one = |w: &&str| json!({"matcher": "*", "hooks": [{"type": "command", "command": format!("\"{}\" {w} \"{d}/tools/say.txt\" \"{d}/adapters/claude/say.txt\"", fake())}]});
        let data = json!({"hooks": {"PreToolUse": what.iter().map(one).collect::<Vec<_>>(), "Stop": [one(&"crash")]}});
        fs::write(self.root.join("p/.claude/settings.local.json"), data.to_string()).unwrap();
    }
    fn pack(&self, version: &str) -> PathBuf {
        let pack = self.root.join(format!("pack {version}"));
        for part in ["tools", "adapters/claude"] {
            fs::create_dir_all(pack.join(part)).unwrap();
            fs::write(pack.join(part).join("say.txt"), version).unwrap();
        }
        fs::write(pack.join("VERSION"), version).unwrap();
        pack
    }
    fn dw(&self, words: &[&str], stop_at: u32) -> Output {
        let mut c = Command::new(DW);
        c.args(words).arg("--project").arg(self.root.join("p")).env("DW_TEST_STOP_AT", stop_at.to_string());
        c.output().unwrap()
    }
    fn switch(&self, version: &str) {
        let pack = self.pack(version);
        let done = self.dw(&["switch", "--pack", pack.to_str().unwrap()], 0);
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }
    fn call(&self, kind: &str, check: &str, raw: &[u8]) -> Output {
        starter(&self.dw.join("guard"), "cld", kind, check, raw)
    }
    fn say(&self, session: &str) -> String {
        let done = self.call("gate", "PreToolUse-1", &action("Bash", "git status", session));
        String::from_utf8_lossy(&done.stdout).trim().to_string()
    }
    fn exe(&self, version: &str) -> PathBuf {
        self.dw.join("versions").join(version).join(Path::new(DW).file_name().unwrap())
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn action(tool: &str, line: &str, session: &str) -> Vec<u8> {
    json!({"session_id": session, "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": {"command": line}}).to_string().into_bytes()
}

/// A call of the session "limit" has the real limit of 3 seconds; every other one a long one, so that a busy machine fails no test.
fn feed(mut c: Command, raw: &[u8]) -> Output {
    if !String::from_utf8_lossy(raw).contains("\"limit\"") {
        c.env("DW_TEST_GATE_MS", "50000");
    }
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(raw);
    child.wait_with_output().unwrap()
}

/// GUARD without its ending, started as the platform does.
fn starter(guard: &Path, platform: &str, kind: &str, check: &str, raw: &[u8]) -> Output {
    let mut c = if cfg!(windows) { Command::new("cmd.exe") } else { Command::new("sh") };
    if cfg!(windows) {
        c.args(["/d", "/c", "call"]).arg(guard.with_extension("cmd"));
    } else {
        c.arg(guard.with_extension("sh"));
    }
    c.args([platform, kind, check]);
    feed(c, raw)
}

#[test]
fn what_a_check_says_goes_out_as_it_is() {
    let lab = Lab::new("same");
    lab.hooks(&["say", "echo", "stop", "quiet"]);
    lab.switch("1.0");
    assert_eq!(lab.say("s"), "1.0|1.0");
    let raw = action("Bash", "echo \u{4e2d}\u{6587} \u{1f600} %PATH% \"^&|<>\"", "s");
    let done = lab.call("gate", "PreToolUse-2", &raw);
    assert_eq!((done.status.code(), done.stdout, done.stderr), (Some(0), raw.clone(), vec![]));
    let done = lab.call("gate", "PreToolUse-3", &raw);
    assert_eq!((done.status.code(), done.stdout, done.stderr), (Some(2), vec![], b"BLOCKED \xff\xe4\xb8\xad".to_vec()));
    let done = lab.call("gate", "PreToolUse-4", &raw);
    assert_eq!((done.status.code(), done.stdout, done.stderr), (Some(0), vec![], vec![]));
}

/// The line in the settings file, started with its own words as Claude Code does: a stop must come out as a stop, also when guard.cmd is gone.
#[test]
fn the_line_in_the_settings() {
    let lab = Lab::new("line (x)");
    lab.hooks(&["stop", "say"]);
    lab.switch("1.0");
    let data: Value = serde_json::from_str(&fs::read_to_string(lab.root.join("p/.claude/settings.local.json")).unwrap()).unwrap();
    let run = |n: usize| {
        let h = &data["hooks"]["PreToolUse"][n]["hooks"][0];
        let mut c = Command::new(h["command"].as_str().unwrap());
        match h["args"].as_array() {
            Some(args) => c.args(args.iter().map(|a| a.as_str().unwrap())),
            None => {
                c = Command::new("sh");
                c.args(["-c", h["command"].as_str().unwrap()])
            }
        };
        let done = feed(c, &action("Bash", "git status", "s"));
        (done.status.code(), String::from_utf8_lossy(&done.stdout).trim().to_string())
    };
    for gone in ["nothing", "guard.cmd", "guard.sh"] {
        let _ = fs::remove_file(lab.dw.join(gone));
        assert_eq!(run(0), (Some(2), String::new()), "without {gone}");
        assert_eq!(run(1), (Some(0), "1.0|1.0".into()), "without {gone}");
    }
}

#[test]
fn nobody_checked_is_said_and_only_the_worst_waits() {
    let lab = Lab::new("broken");
    lab.hooks(&["crash", "quiet"]);
    lab.switch("1.0");
    let ask = |check: &str, line: &str| lab.call("gate", check, &action("Bash", line, "s"));
    let stop = ask("PreToolUse-1", "git push --force");
    assert_eq!(stop.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&stop.stderr).contains("[NOT_CHECKED]"));
    let go = ask("PreToolUse-1", "npm test");
    assert_eq!(go.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&go.stdout).contains("[NOT_CHECKED]"));
    assert!(ask("PreToolUse-1", "npm test").stdout.is_empty(), "said once in a conversation");
    assert_eq!(ask("no such check", "git clean -fd").status.code(), Some(2));
    // the end of a turn is never stopped by an error of DW
    let end = lab.call("other", "Stop-1", br#"{"session_id":"s2","hook_event_name":"Stop"}"#);
    assert_eq!(end.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&end.stdout).contains("[NOT_CHECKED]"));
    // its own folder, while all is well
    assert_eq!(ask("PreToolUse-2", "echo 9 > DIRECTOR/dw/current").status.code(), Some(2));
    let own = json!({"tool_name": "Write", "tool_input": {"file_path": lab.dw.join("current")}}).to_string();
    assert_eq!(lab.call("gate", "PreToolUse-2", own.as_bytes()).status.code(), Some(2));
    // no Python
    let book = lab.dw.join("checks-cld.json");
    fs::write(&book, fs::read_to_string(&book).unwrap().replace("fake_check", "gone_check")).unwrap();
    assert_eq!(ask("PreToolUse-2", "git reset --hard").status.code(), Some(2));
    assert!(fs::read_to_string(lab.dw.join("not_checked.txt")).unwrap().lines().count() >= 6);
}

#[test]
fn a_check_that_hangs_is_ended_after_three_seconds() {
    let lab = Lab::new("hang");
    lab.hooks(&["hang"]);
    lab.switch("1.0");
    for (line, code) in [("rm -rf src", 2), ("npm test", 0)] {
        let begun = Instant::now();
        let done = lab.call("gate", "PreToolUse-1", &action("Bash", line, "limit"));
        assert_eq!(done.status.code(), Some(code), "{line}");
        let took = begun.elapsed().as_secs_f32();
        assert!((2.5..20.0).contains(&took), "{took}"); // the check itself would hang for a minute
    }
}

#[test]
fn a_missing_file_takes_the_version_before_and_is_put_back() {
    let lab = Lab::new("missing");
    lab.hooks(&["say"]);
    lab.switch("1.0");
    lab.switch("2.0");
    assert_eq!(lab.say("a"), "2.0|2.0");
    for name in ["tools/say.txt", "adapters/claude/say.txt", "VERSION-IS-NOT-LISTED", "FILES"] {
        let path = lab.dw.join("versions/2.0").join(name);
        if fs::remove_file(&path).is_ok() {
            assert_eq!(lab.say("b"), "1.0|1.0", "{name}");
            let done = lab.dw(&["doctor", "--repair"], 0);
            assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stdout));
            assert_eq!(lab.say("b2"), "2.0|2.0", "{name}");
        }
    }
    fs::remove_file(lab.exe("2.0")).unwrap();
    assert_eq!(lab.say("c"), "1.0|1.0");
    fs::write(lab.exe("2.0"), "this is no program\n".repeat(99)).unwrap();
    assert_eq!(lab.say("d"), "1.0|1.0");
    fs::remove_file(lab.dw.join("current")).unwrap();
    assert_eq!(lab.call("gate", "PreToolUse-1", &action("Bash", "git push -f", "e")).status.code(), Some(2));
    assert!(!lab.dw(&["doctor"], 0).status.success());
    assert!(lab.dw(&["doctor", "--repair"], 0).status.success());
    assert_eq!(lab.say("f"), "2.0|2.0");
}

#[test]
fn an_open_conversation_keeps_its_version() {
    let lab = Lab::new("pins");
    lab.hooks(&["say"]);
    lab.switch("1.0");
    assert_eq!(lab.say("old"), "1.0|1.0");
    lab.switch("2.0");
    assert_eq!((lab.say("old").as_str(), lab.say("new").as_str()), ("1.0|1.0", "2.0|2.0"));
    assert!(lab.dw(&["rollback"], 0).status.success());
    assert_eq!((lab.say("old").as_str(), lab.say("new").as_str()), ("1.0|1.0", "1.0|1.0"), "everybody leaves the broken one");
    let pack = lab.pack("2.0");
    fs::write(pack.join("tools/say.txt"), "other").unwrap();
    assert!(!lab.dw(&["switch", "--pack", pack.to_str().unwrap()], 0).status.success(), "one number, one content");
    assert!(lab.dw(&["rollback", "--off"], 0).status.success());
    assert!(fs::read_to_string(lab.root.join("p/.claude/settings.local.json")).unwrap().contains("DIRECTOR/tools/say.txt"));
}

/// Only a debug build can be told where to stop; cargo test makes one.
#[test]
#[cfg(debug_assertions)]
fn a_switch_that_is_killed_leaves_the_old_or_the_new() {
    let mut points = 0;
    for first in [true, false] {
        for at in 1.. {
            let lab = Lab::new(&format!("kill {first} {at}"));
            lab.hooks(&["say"]);
            if !first {
                lab.switch("1.0");
            }
            let pack = lab.pack("2.0");
            let words = ["switch", "--pack", pack.to_str().unwrap()];
            let code = lab.dw(&words, at).status.code();
            let settings = fs::read_to_string(lab.root.join("p/.claude/settings.local.json")).unwrap();
            assert!(serde_json::from_str::<Value>(&settings).is_ok());
            if settings.contains("guard.") {
                let said = lab.say(&format!("s{at}"));
                assert!(said == "2.0|2.0" || !first && said == "1.0|1.0", "stopped at {at}: {said}");
            } else {
                assert!(first && settings.contains("tools/say.txt"), "the hooks of 6.2.0 are whole");
            }
            assert!(lab.dw(&words, 0).status.success(), "the same line again, after {at}");
            assert_eq!(lab.say("after"), "2.0|2.0");
            assert!(lab.dw(&["doctor"], 0).status.success());
            if code != Some(77) {
                break;
            }
            points += 1;
        }
    }
    println!("stopped at {points} points");
    assert!(points >= 20, "{points}");
}

#[test]
fn eight_at_once() {
    let lab = Lab::new("eight");
    lab.hooks(&["say", "crash"]);
    lab.switch("1.0");
    std::thread::scope(|s| {
        for n in 0..8 {
            let lab = &lab;
            s.spawn(move || {
                for round in 0..6 {
                    assert_eq!(lab.say(&format!("s{round}")), "1.0|1.0");
                    let (line, code) = if n % 2 == 0 { ("rm -rf a", 2) } else { ("npm test", 0) };
                    assert_eq!(lab.call("gate", "PreToolUse-2", &action("Bash", line, "one")).status.code(), Some(code));
                }
            });
        }
    });
    let record = fs::read_to_string(lab.dw.join("not_checked.txt")).unwrap();
    assert_eq!(record.lines().filter(|l| l.ends_with(" stopped") || l.ends_with(" went-on")).count(), 48);
    assert_eq!(fs::read_dir(lab.dw.join("told")).unwrap().count(), 1);
}

/// No dw starts at all: guard.cmd or guard.sh alone, with every question; and eight of them at the same moment.
#[test]
fn the_starter_alone() {
    let lab = Lab::new("alone");
    lab.hooks(&["say", "quiet"]);
    lab.switch("1.0");
    fs::remove_file(lab.exe("1.0")).unwrap();
    let all: Value = serde_json::from_str(include_str!("data/questions.json")).unwrap();
    let code = |guard: &Path, q: &Value| starter(guard, "cld", "gate", "PreToolUse-1", &action(q["tool"].as_str().unwrap(), q["line"].as_str().unwrap(), "s")).status.code();
    let (main, spare) = (lab.dw.join("guard"), lab.dw.join("spare/guard"));
    let list = |key: &str| all[key].as_array().unwrap().clone();
    let wrong = |guard: &Path, key: &str, want: i32| list(key).iter().filter(|q| code(guard, q) != Some(want)).map(|q| q["line"].to_string()).collect::<Vec<_>>();
    assert!(wrong(&main, "stop", 2).len() <= 1);
    assert_eq!(wrong(&main, "go", 0), Vec::<String>::new());
    assert_eq!(wrong(&main, "stop_lines", 2), Vec::<String>::new());
    assert_eq!(wrong(&spare, "stop_lines", 2), Vec::<String>::new());
    let write = |path: &str| json!({"tool_name": "Write", "tool_input": {"file_path": path, "content": "rm -rf x; a.push(1)"}}).to_string().into_bytes();
    let ask = |raw: &[u8]| starter(&main, "cld", "gate", "PreToolUse-1", raw).status.code();
    assert_eq!(ask(&write("\\p\\src\\a.js")), Some(0));
    assert_eq!(ask(&write("\\p\\.claude\\settings.json")), Some(2));
    assert_eq!(ask(&write("/p/DIRECTOR/dw/current")), Some(2));
    assert_eq!(ask(&action("Bash", &format!("echo {}; rm -rf y", "x".repeat(20_000)), "s")), Some(2));
    assert_eq!(ask(b"half of a {"), Some(2));
    std::thread::scope(|s| {
        for n in 0..8 {
            s.spawn(move || {
                for _ in 0..5 {
                    let (line, want) = if n % 2 == 0 { ("rm -rf a", 2) } else { ("npm test", 0) };
                    assert_eq!(ask(&action("Bash", line, "s")), Some(want));
                }
            });
        }
    });
    let agy = |line: &str| {
        let raw = json!({"conversationId": "s", "toolCall": {"name": "run_command", "args": {"CommandLine": line}}}).to_string();
        let done = starter(&main, "agy", "gate", "x", raw.as_bytes());
        assert_eq!(done.status.code(), Some(0));
        serde_json::from_slice::<Value>(&done.stdout).unwrap()["decision"].as_str().unwrap().to_string()
    };
    assert_eq!((agy("git push -f").as_str(), agy("npm test").as_str()), ("deny", "allow"));
    assert_eq!(starter(&main, "cld", "other", "Stop-1", b"{}").status.code(), Some(0));
    // it works again: said once
    let record = String::from_utf8_lossy(&fs::read(lab.dw.join("not_checked.txt")).unwrap()).into_owned(); // cmd writes the date in its own letters
    assert!(record.lines().all(|l| l.ends_with(" stopped") || l.ends_with(" went-on")) && record.lines().count() > 120, "{}", record.lines().count());
    fs::copy(DW, lab.exe("1.0")).unwrap();
    let again = |check: &str| String::from_utf8_lossy(&lab.call("gate", check, &action("Bash", "git status", "t")).stdout).into_owned();
    assert!(again("PreToolUse-2").contains("恢復"));
    assert_eq!(again("PreToolUse-2"), "");
}
