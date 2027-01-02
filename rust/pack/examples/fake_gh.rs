//! Stands in for the gh of GitHub in tests/release.rs and in a rehearsal: nothing leaves this computer. FAKE_GH: its folder. state.json there: {"runs": [..], "OWNER/NAME": {TAG: {"draft", "first", "latest", "files": {NAME: SHA-256}}}}.
//! calls.txt: what it was asked. stop.txt: the number of the call that fails. spoil.txt: a file that comes up broken is named there.
use serde_json::{Map, Value, json};
use std::fs;
use std::path::PathBuf;

fn run(words: &[String]) -> Result<String, String> {
    let home = PathBuf::from(std::env::var("FAKE_GH").map_err(|e| e.to_string())?);
    let text = |name: &str| fs::read_to_string(home.join(name)).unwrap_or_default();
    let calls = text("calls.txt") + &words.join(" ") + "\n";
    fs::write(home.join("calls.txt"), &calls).map_err(|e| e.to_string())?;
    if text("stop.txt").trim() == calls.lines().count().to_string() {
        return Err("the line is down".into());
    }
    let mut state: Value = serde_json::from_str(&text("state.json")).unwrap_or_else(|_| json!({}));
    let of = |name: &str| words.iter().zip(words.iter().skip(1)).find(|(w, _)| *w == name).map(|(_, v)| v.clone());
    let has = |name: &str| words.iter().any(|w| w == name);
    if words.first().is_some_and(|w| w == "api") {
        return Ok(json!({"workflow_runs": state.get("runs").cloned().unwrap_or_else(|| json!([]))}).to_string());
    }
    let (what, tag) = (words.get(1).map(String::as_str).unwrap_or(""), words.get(2).cloned().unwrap_or_default());
    let all = state.as_object_mut().ok_or("state.json")?.entry(of("--repo").ok_or("--repo")?).or_insert_with(|| json!({})).as_object_mut().ok_or("state.json")?;
    let flag = |r: &Value, k: &str| r.get(k) == Some(&Value::Bool(true));
    match what {
        "list" => return Ok(Value::Array(all.iter().map(|(t, r)| json!({"tagName": t, "isDraft": flag(r, "draft"), "isPrerelease": flag(r, "first"), "isLatest": flag(r, "latest")})).collect()).to_string()),
        "view" => {
            let files = all.get(&tag).and_then(|r| r.get("files")).and_then(Value::as_object).ok_or("release not found")?;
            return Ok(json!({"assets": files.iter().map(|(n, s)| json!({"name": n, "digest": format!("sha256:{}", s.as_str().unwrap_or(""))})).collect::<Vec<_>>()}).to_string());
        }
        "create" if all.contains_key(&tag) => return Err("a release with this tag is there".into()),
        "create" => {
            all.insert(tag, json!({"draft": has("--draft"), "first": has("--prerelease"), "latest": false, "files": {}}));
        }
        "upload" => {
            let files = all.get_mut(&tag).and_then(|r| r.get_mut("files")).and_then(Value::as_object_mut).ok_or("release not found")?;
            for path in words.iter().skip(6).map(PathBuf::from) {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let bytes = if text("spoil.txt").trim() == name { Vec::new() } else { fs::read(&path).map_err(|e| e.to_string())? };
                files.insert(name, dw_pack::make::sha(&bytes).into());
            }
        }
        "edit" => {
            if has("--latest") {
                all.values_mut().filter_map(Value::as_object_mut).for_each(|r| drop(r.insert("latest".into(), false.into())));
            }
            let one: &mut Map<String, Value> = all.get_mut(&tag).and_then(Value::as_object_mut).ok_or("release not found")?;
            for (word, key, to) in [("--draft=true", "draft", true), ("--draft=true", "latest", false), ("--draft=false", "draft", false), ("--latest", "latest", true), ("--prerelease", "first", true)] {
                if has(word) {
                    one.insert(key.into(), to.into());
                }
            }
        }
        _ => return Err(format!("not known here: {what}")),
    }
    fs::write(home.join("state.json"), state.to_string()).map_err(|e| e.to_string())?;
    Ok(String::new())
}

fn main() {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(said) => println!("{said}"),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1);
        }
    }
}
