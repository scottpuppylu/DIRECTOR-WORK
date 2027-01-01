//! Stands for the checks of a version that needs no Python: stops a forced push, lets the rest go. stand_in agy|other|deaf|strict: as Antigravity reads it, as the others
//! do, one that stops nothing, one that stops everything.
#![allow(clippy::indexing_slicing)] // serde_json answers null, it does not panic
use std::io::Read;

/// As `codex app-server` answers hooks/list; the file `trust` beside it says what the user has done so far.
fn codex() {
    let trust = std::env::current_exe().ok().and_then(|e| std::fs::read_to_string(e.with_file_name("trust")).ok()).unwrap_or_default();
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let Ok(said) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        if said["method"] != "hooks/list" {
            println!("{{\"id\": 1, \"result\": {{}}}}\n{{\"method\": \"configWarning\"}}");
        } else if trust == "junk" {
            println!("no json\n{{\"id\": 2, \"error\": {{\"code\": -32601}}}}");
        } else {
            let rows = said["params"]["cwds"].as_array().into_iter().flatten().map(|folder| {
                let file = std::path::Path::new(folder.as_str().unwrap_or("")).join(".codex/hooks.json");
                let all: serde_json::Value = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                let mut hooks = Vec::new();
                for hook in all["hooks"].as_object().into_iter().flat_map(|o| o.values()).flat_map(|v| v.as_array().into_iter().flatten()).flat_map(|m| m["hooks"].as_array().into_iter().flatten()) {
                    hooks.push(serde_json::json!({"command": hook["command"], "enabled": trust != "disabled", "trustStatus": if trust == "disabled" { "trusted" } else { trust.as_str() }}));
                }
                serde_json::json!({"cwd": folder, "hooks": if trust == "folder" { Vec::new() } else { hooks }})
            });
            println!("{}", serde_json::json!({"id": 2, "result": {"data": rows.collect::<Vec<_>>()}}));
        }
    }
}

fn main() {
    let how = std::env::args().nth(1).unwrap_or_default();
    if how == "app-server" {
        return codex();
    }
    let mut raw = String::new();
    // a busy computer: the file `slow` beside it says for how many milliseconds
    let slow = std::env::current_exe().ok().and_then(|e| std::fs::read_to_string(e.with_file_name("slow")).ok()).and_then(|t| t.parse().ok());
    std::thread::sleep(std::time::Duration::from_millis(slow.unwrap_or(0)));
    let _ = std::io::stdin().read_to_string(&mut raw);
    let push = raw.contains("push --force") || raw.starts_with("refs/heads/");
    let deaf = how == "deaf" || std::env::current_exe().is_ok_and(|e| e.with_file_name("deaf").exists());
    let stop = (push && !deaf) || how == "strict";
    // as the checks of 6.x do: a note of what it was asked
    if let Some(director) = std::env::current_exe().ok().and_then(|e| Some(e.ancestors().find(|a| a.ends_with("DIRECTOR"))?.to_path_buf())) {
        let _ = std::fs::create_dir_all(director.join(".dw_state")).and_then(|()| std::fs::write(director.join(".dw_state/asked.json"), &raw));
    }
    if how == "agy" {
        println!("{{\"decision\": \"{}\"}}", if stop { "deny" } else { "allow" });
    } else if stop {
        eprintln!("BLOCKED");
        std::process::exit(2);
    }
}
