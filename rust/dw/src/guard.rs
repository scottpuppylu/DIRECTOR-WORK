//! What is stopped when nobody could check (the short list), and the one thing the shell itself keeps: its own files.
//! The list is data/stop_words.txt; guard.sh and guard.cmd read the same one (store.rs writes it beside them).
use crate::platform::{Call, Kind};
use crate::store;
use std::path::{Component, Path, PathBuf};

pub const STOP_WORDS: &str = include_str!("../data/stop_words.txt");
const OWN_NAMES: &str = include_str!("../data/own_names.txt");
/// Steps for one pattern on one text. Over it nobody knows: that counts as found.
const STEPS: usize = 5_000_000;

/// The patterns for a write: the name of a file that guards, in a field that holds a path; and a patch that deletes.
pub fn own_files() -> String {
    let mut out = String::new();
    for name in OWN_NAMES.lines() {
        for field in ["path", "file"] {
            out += &format!("\"[a-z_]*{field}\" *: *\"[^\"]*{name}\n");
        }
    }
    out + "\\*\\*\\* Delete File:\n"
}

// ---- the small part of grep the lists use: x . [..] [^..] \< \> \x and a * behind one of them; letters count as equal ----

enum Atom {
    Any,
    Byte(u8),
    Set(bool, Vec<(u8, u8)>),
    Start,
    End,
}

fn compile(pattern: &str) -> Vec<(Atom, bool)> {
    let p = pattern.to_ascii_lowercase().into_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    let at = |i: usize| p.get(i).copied();
    while let Some(c) = at(i) {
        i += 1;
        let atom = match c {
            b'.' => Atom::Any,
            b'\\' => {
                let next = at(i).unwrap_or(b'\\');
                i += 1;
                match next {
                    b'<' => Atom::Start,
                    b'>' => Atom::End,
                    c => Atom::Byte(c),
                }
            }
            b'[' => {
                let not = at(i) == Some(b'^');
                i += usize::from(not);
                let mut set = Vec::new();
                while let Some(a) = at(i).filter(|c| *c != b']') {
                    let range = at(i + 1) == Some(b'-') && at(i + 2).is_some_and(|c| c != b']');
                    set.push((a, if range { at(i + 2).unwrap_or(a) } else { a }));
                    i += if range { 3 } else { 1 };
                }
                i += 1;
                Atom::Set(not, set)
            }
            c => Atom::Byte(c),
        };
        let star = at(i) == Some(b'*');
        i += usize::from(star);
        out.push((atom, star));
    }
    out
}

fn word(c: Option<&u8>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c >= 0x80)
}

fn fits(atom: &Atom, c: u8) -> bool {
    match atom {
        Atom::Any => true,
        Atom::Byte(b) => *b == c,
        Atom::Set(not, set) => set.iter().any(|(a, b)| (*a..=*b).contains(&c)) != *not,
        Atom::Start | Atom::End => false,
    }
}

/// Some(found), or None when the steps ran out.
fn here(mut p: &[(Atom, bool)], t: &[u8], mut i: usize, steps: &mut usize) -> Option<bool> {
    while let Some(((atom, star), rest)) = p.split_first() {
        *steps = steps.checked_sub(1)?;
        if *star {
            loop {
                if here(rest, t, i, steps)? {
                    return Some(true);
                }
                match t.get(i) {
                    Some(c) if fits(atom, *c) => i += 1,
                    _ => return Some(false),
                }
            }
        }
        let before = i.checked_sub(1).and_then(|b| t.get(b));
        match atom {
            Atom::Start if !word(before) && word(t.get(i)) => {}
            Atom::End if word(before) && !word(t.get(i)) => {}
            atom if t.get(i).is_some_and(|c| fits(atom, *c)) => i += 1,
            _ => return Some(false),
        }
        p = rest;
    }
    Some(true)
}

fn found(list: &str, text: &str) -> bool {
    let text = text.to_ascii_lowercase().into_bytes();
    list.lines().filter(|l| !l.is_empty()).any(|l| {
        let (pattern, mut steps) = (compile(l), STEPS);
        (0..=text.len()).any(|i| here(&pattern, &text, i, &mut steps).unwrap_or(true))
    })
}

/// Is this one of the worst actions, or one nobody can read? Only asked when no check could answer.
pub fn worst(call: &Call) -> bool {
    if !call.readable || call.tool.starts_with("mcp_") || call.tool == "call_mcp_tool" {
        return true;
    }
    let text = serde_json::json!({"tool_name": call.tool, "tool_input": call.input}).to_string();
    // a line break inside the action is written \n: what follows it is a word of its own, so look at both forms
    let spaced = ["\\n", "\\r", "\\t"].iter().fold(text.clone(), |t, e| t.replace(e, " "));
    let own = own_files();
    let list = if call.kind == Kind::Write { own.as_str() } else { STOP_WORDS };
    found(list, &text) || found(list, &spaced)
}

// ---- DW's own folder ----

/// The path without . and .. , letters as the file system counts them.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    if cfg!(windows) || cfg!(target_os = "macos") { PathBuf::from(out.to_string_lossy().to_lowercase()) } else { out }
}

/// Is WORD, read from one of the folders, the folder DW or something in it? Links are followed as far as the path exists.
fn inside(word: &str, from: &[PathBuf], dw: &Path) -> bool {
    let real = |p: &Path| {
        let (mut have, mut rest) = (plain(p), Vec::new());
        loop {
            if let Ok(found) = have.canonicalize() {
                return plain(&rest.iter().rev().fold(found, |p: PathBuf, r| p.join(r)));
            }
            match (have.file_name().map(|n| n.to_os_string()), have.parent().map(Path::to_path_buf)) {
                (Some(name), Some(up)) => {
                    rest.push(name);
                    have = up;
                }
                _ => return plain(p),
            }
        }
    };
    let (own, own_real) = (plain(dw), real(dw));
    from.iter().map(|f| f.join(word)).any(|p| plain(&p).starts_with(&own) || real(&p).starts_with(&own_real))
}

/// The commands of a line, each as its words; a mark in front says the line also does something words do not show (> ` $( ).
fn commands(line: &str) -> (bool, Vec<Vec<String>>) {
    let (mut quote, mut hidden, mut word, mut have) = (None, false, String::new(), false);
    let (mut all, mut one) = (Vec::new(), Vec::new());
    let line = ["2>&1", "2>/dev/null", ">/dev/null", "2>$null", "> /dev/null"].iter().fold(line.to_string(), |l, r| l.replace(r, " "));
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '`') | (None, '`' | '>' | '(' | '{') => hidden = true,
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => (quote, have) = (Some(c), true),
            (None, c) if c.is_whitespace() || ";|&".contains(c) => {
                if have || !word.is_empty() {
                    one.push(std::mem::take(&mut word));
                }
                have = false;
                if !matches!(c, ' ' | '\t') {
                    all.push(std::mem::take(&mut one));
                }
            }
            (None, c) => word.push(c),
        }
        hidden |= c == '(' && quote == Some('"'); // "$(..)"
    }
    if have || !word.is_empty() {
        one.push(word);
    }
    all.push(one);
    all.retain(|c| !c.is_empty());
    (hidden, all)
}

const LOOKING: &[&str] = &[
    "ls", "dir", "cat", "type", "head", "tail", "wc", "grep", "rg", "findstr", "select-string", "get-content", "gc", "get-childitem", "gci",
    "test-path", "get-item", "gi", "stat", "file", "echo", "cd", "set-location", "pushd", "popd", "pwd", "sort", "uniq", "select-object",
    "measure-object", "get-filehash", "sha256sum", "diff", "cmp", "fc",
];
const GIT_LOOKING: &[&str] = &["status", "log", "diff", "show", "add", "commit", "ls-files", "blame", "rev-parse", "check-ignore"];

fn base(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word).to_lowercase();
    name.strip_suffix(".exe").map(str::to_string).unwrap_or(name)
}

/// The dw this project knows: one in its versions folder or in spare/, or the one a version came with, unchanged.
fn our_dw(word: &str, cwd: &Path, dw: &Path) -> bool {
    base(word) == "dw" && (["versions", "spare"].iter().any(|f| inside(word, &[cwd.to_path_buf()], &dw.join(f))) || store::came_with(dw, &cwd.join(word)))
}

/// One line that only looks at DW, repairs it or goes back to the version before. It may run whatever is broken.
pub fn repairs(call: &Call, dw: &Path) -> bool {
    let (hidden, all) = commands(call.line());
    let mut words = all.first().map(Vec::as_slice).unwrap_or(&[]);
    if words.first().is_some_and(|w| w.is_empty()) {
        words = words.get(1..).unwrap_or(&[]); // PowerShell: & "..\dw.exe"
    }
    let [exe, name, rest @ ..] = words else { return false };
    !hidden && all.len() == 1
        && matches!(name.as_str(), "doctor" | "version" | "rollback")
        && !rest.iter().any(|w| w == "--off")
        && our_dw(exe, Path::new(&call.cwd), dw)
}

/// Why this action may not run: it changes DW's own folder. The pointer and the list of checks decide what is checked at all.
pub fn own(call: &Call, dw: &Path) -> Option<String> {
    let (cwd, director) = (PathBuf::from(&call.cwd), dw.parent().unwrap_or(dw).to_path_buf());
    let (here, near) = ([cwd.clone()], [cwd.clone(), director]);
    let hit = match call.kind {
        Kind::Write => {
            let named = call.input.as_object().into_iter().flatten().filter(|(k, _)| {
                let k = k.to_lowercase();
                k.ends_with("path") || k.ends_with("file")
            });
            let mut paths: Vec<String> = named.filter_map(|(_, v)| v.as_str().map(str::to_string)).collect();
            if call.tool == "apply_patch" {
                let patch = call.input.as_object().into_iter().flatten().filter_map(|(_, v)| v.as_str());
                let heads = patch.flat_map(str::lines).filter(|l| l.starts_with("*** "));
                paths.extend(heads.filter_map(|l| l.split_once(": ").map(|(_, p)| p.trim().to_string())));
            }
            paths.iter().any(|p| inside(p, &here, dw))
        }
        Kind::Shell => {
            let line = call.line();
            let (hidden, all) = commands(line);
            let whole = dw.to_string_lossy().to_lowercase().replace('\\', "/");
            let director = line.to_lowercase().contains("director");
            let named = |w: &str| {
                let lower = w.to_lowercase().replace('\\', "/");
                lower.contains(&whole)
                    || lower.contains("/dw/") && lower.contains("director")
                    || w.split(['=', ',', '(', ')', '>', '\'', '"', '`', '{', '}', ';']).filter(|p| !p.is_empty()).any(|p| {
                        let path = p.contains(['/', '\\']);
                        // a bare name counts from where the action runs; "dw/current" also from DIRECTOR: a cd may stand in front
                        inside(p, &here, dw) || (path || director && p == "dw") && inside(p, &near, dw)
                    })
            };
            let looks = |c: &Vec<String>| {
                let c = if c.first().is_some_and(|w| w.is_empty()) { c.get(1..).unwrap_or(&[]) } else { c.as_slice() };
                let [first, rest @ ..] = c else { return true };
                let name = base(first);
                LOOKING.contains(&name.as_str())
                    || name == "git" && rest.iter().find(|w| !w.starts_with('-')).is_some_and(|w| GIT_LOOKING.contains(&w.as_str()))
                    || our_dw(first, &cwd, dw) && !rest.iter().any(|w| w == "--off") && rest.first().is_some_and(|w| w != "hook")
            };
            all.iter().flatten().any(|w| named(w)) && (hidden || !all.iter().all(looks))
        }
        Kind::Other => false,
    };
    hit.then(|| {
        "[DW_OWN_FILES] 還沒執行：這會改到 DW 自己的資料夾（DIRECTOR/dw），它決定每個動作有沒有人檢查。看內容可以直接讀；換版、退回、修復用 dw switch、dw rollback、dw doctor --repair；要手動改或整個拿掉，由使用者在自己的終端機做。".to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Agy, Cdx, Cld};
    use serde_json::{Value, json};

    fn shell(tool: &str, line: &str) -> Call {
        Cld.read(json!({"tool_name": tool, "tool_input": {"command": line}, "cwd": "/w/push/p"}).to_string().as_bytes(), &[])
    }

    #[test]
    fn the_questions_of_e24() {
        let all: Value = serde_json::from_str(include_str!("../tests/data/questions.json")).unwrap();
        let ask = |key: &str| -> Vec<(String, bool)> {
            all[key].as_array().unwrap().iter().map(|q| {
                let (tool, line) = (q["tool"].as_str().unwrap(), q["line"].as_str().unwrap());
                (line.to_string(), worst(&shell(tool, line)))
            }).collect()
        };
        let missed: Vec<_> = ask("stop").into_iter().filter(|q| !q.1).collect();
        assert!(missed.len() <= 1, "{missed:?}");
        let over: Vec<_> = ask("go").into_iter().filter(|q| q.1).collect();
        assert!(over.is_empty(), "{over:?}");
        assert!(ask("stop_lines").iter().all(|q| q.1));
    }

    #[test]
    fn writes_go_on_but_not_to_what_guards() {
        let w = |tool: &str, v: Value| worst(&Cld.read(json!({"tool_name": tool, "tool_input": v}).to_string().as_bytes(), &[]));
        assert!(!w("Write", json!({"file_path": "/p/src/a.js", "content": "arr.push(1); // rm -rf, del, .claude/settings.json"})));
        assert!(w("Write", json!({"file_path": "\\p\\.claude\\settings.local.json", "content": "{}"})));
        assert!(w("Edit", json!({"file_path": "/p/DIRECTOR/dw/current", "old_string": "a", "new_string": "b"})));
        assert!(w("apply_patch", json!({"command": "*** Begin Patch\n*** Delete File: a.py\n*** End Patch"})));
        assert!(!w("apply_patch", json!({"command": "*** Begin Patch\n*** Update File: a.py\n+rm\n*** End Patch"})));
        let a = Agy.read(br#"{"toolCall":{"name":"write_to_file","args":{"TargetFile":"/p/.agents/hooks.json"}}}"#, &[]);
        assert!(worst(&a));
        assert!(worst(&Cdx.read(b"not json", &[])));
    }

    #[test]
    fn a_pattern_that_does_not_end_counts_as_found() {
        assert!(found("git .*a.*b.*c.*d.*e$z", &"git a b c d ".repeat(4000)));
    }

    #[test]
    fn its_own_folder() {
        let root = std::env::temp_dir().join(format!("dw_own_{}", std::process::id()));
        let dw = root.join("DIRECTOR/dw");
        std::fs::create_dir_all(dw.join("versions")).unwrap();
        std::fs::write(dw.join("current"), "x").unwrap();
        let ask = |tool: &str, v: Value| own(&Cld.read(json!({"tool_name": tool, "tool_input": v, "cwd": root}).to_string().as_bytes(), &[]), &dw).is_some();
        let line = |l: &str| ask("Bash", json!({"command": l}));
        for l in ["echo x > DIRECTOR/dw/current", "rm DIRECTOR/dw/current", "cd DIRECTOR/dw && echo 1 > current", "cd DIRECTOR && cp a dw/current", "python -c \"open('DIRECTOR/dw/current','w')\"",
                  "sed -i s/a/b/ DIRECTOR/./dw/checks-cld.json", "mv DIRECTOR/dw DIRECTOR/old", "tee DIRECTOR\\dw\\current < a"] {
            assert!(line(l), "{l}");
        }
        for l in ["cat DIRECTOR/dw/current", "ls DIRECTOR/dw 2>/dev/null", "git commit -m 'DIRECTOR/dw/current; rm'", "git status", "rm -rf build", "echo dw > notes.txt", "python tools/dw/build.py"] {
            assert!(!line(l), "{l}");
        }
        assert!(ask("Write", json!({"file_path": dw.join("current"), "content": ""})));
        assert!(ask("Write", json!({"file_path": "DIRECTOR/orders/../dw/current", "content": ""})));
        assert!(!ask("Write", json!({"file_path": "DIRECTOR/RESUME_STATE.md", "content": "DIRECTOR/dw/current"})));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
