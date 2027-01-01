//! The questions of the old tools with the answers 6.2.0 gives (data/questions.json, made by make_questions.py), put to dw.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // a test that ends here has failed
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn questions(kind: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(include_str!("data/questions.json")).unwrap();
    all[kind].as_array().unwrap().iter().filter(|q| q["only"].is_null() || cfg!(windows)).cloned().collect()
}

fn flat(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn git(at: &Path, words: &[&str]) -> bool {
    Command::new("git").arg("-C").arg(at).args(words).output().unwrap().status.success()
}

fn repo(tmp: &Path, q: &Value) -> PathBuf {
    let root = tmp.join("a repo");
    fs::create_dir_all(&root).unwrap();
    assert!(git(&root, &["init", "-q", "-b", "main"]));
    assert!(git(&root, &["config", "core.excludesFile", ".git/none"])); // not what this computer ignores everywhere
    for (name, text) in q["files"].as_object().into_iter().flatten() {
        fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
        fs::write(root.join(name), text.as_str().unwrap()).unwrap();
    }
    for name in q["tracked"].as_array().into_iter().flatten() {
        assert!(git(&root, &["add", "-f", name.as_str().unwrap()]));
    }
    assert!(git(&root, &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "--allow-empty", "-m", "i"]));
    if let Some(text) = q["exclude"].as_str() {
        fs::create_dir_all(root.join(".git/info")).unwrap();
        fs::write(root.join(".git/info/exclude"), text).unwrap();
    }
    if !q["worktree"].is_null() {
        assert!(git(&root, &["worktree", "add", "-q", "../wt", "-b", "side"]));
    }
    root
}

#[test]
fn what_stays_out_of_git() {
    let mut other = Vec::new();
    for (n, q) in questions("hide").iter().enumerate() {
        let tmp = std::env::temp_dir().join(format!("dw hide {n} {}", std::process::id()));
        let root = repo(&tmp, q);
        let real = PathBuf::from(flat(&fs::canonicalize(&tmp).unwrap()).trim_start_matches("//?/"));
        let fill = |w: &str| w.replace("{repo}", &flat(&real.join("a repo"))).replace("{wt}", &flat(&real.join("wt"))).replace("{out}", &flat(&real.join("out")));
        let mut runs = Vec::new();
        for r in q["runs"].as_array().unwrap() {
            let mut words = vec!["--project".to_string(), fill(r["at"].as_str().unwrap_or("{repo}"))];
            let add: Vec<String> = r["add"].as_array().into_iter().flatten().map(|w| fill(w.as_str().unwrap())).collect();
            // the two entries every project has come with each call; without one more to add they are all there is
            words.extend(add.iter().flat_map(|w| ["--hide".to_string(), w.clone()]));
            if add.is_empty() {
                words.extend(["--hide".into(), ".claude/settings.local.json".into()]);
            }
            if !r["check"].is_null() {
                words.push("--dry-run".into());
            }
            let (said, code) = dw_care::run("install", &words).unwrap();
            let rows: BTreeMap<String, String> = said.lines().filter_map(|l| {
                let (state, rest) = l.split_once(' ')?;
                ["OK", "DONE", "TODO", "FAIL"].contains(&state).then(|| Some((rest.trim_start().split_once('：')?.0.to_string(), state.to_string())))?
            }).collect();
            let lines: Vec<String> = fs::read_to_string(root.join(".git/info/exclude")).unwrap_or_default().lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect();
            let mut lines = lines;
            lines.sort();
            runs.push(json!({"fine": code == 0, "rows": rows, "lines": lines}));
        }
        let seen: Vec<&str> = q["seen"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|n| !git(&root, &["check-ignore", "-q", n])).collect();
        let mut want = q["answer"].clone();
        for run in want["runs"].as_array_mut().unwrap() {
            let mut lines: Vec<String> = serde_json::from_value(run["lines"].take()).unwrap();
            lines.sort(); // the order of the lines is the order of the entries, and says nothing
            run["lines"] = json!(lines);
        }
        let got = json!({"runs": runs, "seen": seen, "own": fs::read_to_string(root.join("DIRECTOR/.gitignore")).ok()});
        if got != want {
            other.push(format!("{}\n  6.2.0 {want}\n  dw    {got}", q["name"]));
        }
        let _ = fs::remove_dir_all(&tmp);
    }
    assert!(other.is_empty(), "{} other answers\n{}", other.len(), other.join("\n"));
}

#[test]
fn which_files_a_hook_runs() {
    let root = Path::new(if cfg!(windows) { "C:/none/a repo" } else { "/none/a repo" });
    for q in questions("scripts") {
        let line = q["line"].as_str().unwrap().replace("{repo}", &flat(root));
        let mut got: Vec<String> = dw_care::health::scripts(&line, root).iter().map(|p| flat(p).replace(&flat(root), "{repo}")).collect();
        got.sort();
        got.dedup();
        assert_eq!(json!(got), q["answer"], "{line}");
    }
}
