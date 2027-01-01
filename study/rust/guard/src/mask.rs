//! Keys and passwords in a text, covered; and a commit that would put one into git.
use crate::decide::Line;
use crate::paths::{join, last};
use crate::world::git;
use crate::writes::git_place;
use rules::re::{self, budget};
use rules::{Re, py, re as rx};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock};

struct Kinds {
    /// the whole match is the secret
    whole: Vec<(String, Arc<Re>)>,
    /// group 1 stays, the rest is the secret
    tail: Vec<(String, Arc<Re>)>,
    mask: Arc<Re>,
    reads_env: Arc<Re>,
    kind: Arc<Re>,
    calls: Arc<Re>,
    new: Arc<Re>,
    nothing: Arc<Re>,
    plain_file: Arc<Re>,
    field: Arc<Re>,
    end: String,
}

static KINDS: LazyLock<Option<Kinds>> = LazyLock::new(|| {
    let all: Value = serde_json::from_str(include_str!("../data/mask.json")).ok()?;
    let one = |v: &Value| re::made(v["pattern"].as_str()?, u32::try_from(v["flags"].as_u64()?).ok()?).ok();
    let list = |v: &Value| v.as_array()?.iter().map(|k| Some((k["kind"].as_str()?.to_owned(), one(k)?))).collect::<Option<Vec<_>>>();
    Some(Kinds {
        whole: list(&all["whole"])?, tail: list(&all["tail"])?, mask: one(&all["mask"])?, reads_env: one(&all["reads_env"])?, kind: one(&all["type"])?, calls: one(&all["calls"])?,
        new: one(&all["new"])?, nothing: one(&all["nothing"])?, plain_file: one(&all["plain_file"])?, field: one(&all["field"])?, end: all["end"].as_str()?.to_owned(),
    })
});

/// The text could not be looked through: nobody may show it as if it were clean.
#[derive(Debug, PartialEq)]
pub struct NotLooked;

/// A file that holds values and no program text.
pub fn holds_values(name: &str) -> bool {
    KINDS.as_ref().is_none_or(|k| k.plain_file.is(name))
}

/// Is what stands at `at`, behind the name that starts at `start`, program text and no secret?
fn program_text(k: &Kinds, text: &str, start: usize, at: usize, plain: bool) -> bool {
    let Some(head) = rx!(r#"(.*?)["'\\]*(\s*)([:=])(\s*)"#, re::S).full(py::cut(text, start, at)) else { return false };
    let name = head.g(1).rsplit('.').next().unwrap_or("");
    let from = text.get(..start).and_then(|t| t.rfind('\n')).map_or(0, |i| i + 1);
    let near = text.get(..start).and_then(|t| t.char_indices().rev().nth(1_999)).map_or(0, |c| c.0);
    let line = py::cut(text, from.max(near), start);
    let (capitals, joined) = (name == name.to_uppercase(), head.g(3) == "=" && head.g(2).is_empty() && head.g(4).is_empty());
    let count = |c: &[char]| line.matches(c).count();
    let inside = count(&['(', '{']) > count(&[')', '}']);
    if k.reads_env.at(text, at).is_some() {
        return true;
    }
    if plain {
        return false;
    }
    let here = |p: &str| re::made(&format!("{p}{}", k.end), re::M).is_ok_and(|r| r.at(text, at).is_some());
    if !capitals && !line.ends_with('-') && here(&format!(r"\$?{}", re::escape(name))) {
        return true;
    }
    if head.g(3) == ":" && (k.kind.at(text, at).is_some() || name == "id-token" && here("(?:read|write|none)")) {
        return true;
    }
    if joined && !inside {
        return false;
    }
    if k.new.at(text, at).is_some() || k.nothing.at(text, at).is_some() {
        return true;
    }
    let called = !capitals && (head.g(3) == "=" || inside);
    called && here(&format!(r"[A-Za-z_$]+(?:\??\.[A-Za-z_$]+)*\??\.{}", re::escape(name))) || called && k.calls.at(text, at).is_some()
}

/// The text with its secrets covered, and the kinds that were found.
pub fn mask(text: &str, plain: bool) -> Result<(String, BTreeSet<String>), NotLooked> {
    let k = KINDS.as_ref().ok_or(NotLooked)?;
    let (mut text, mut found) = (text.to_owned(), BTreeSet::new());
    let clean = budget::quiet();
    for (kind, r) in &k.whole {
        text = r.sub(&text, |_| {
            found.insert(kind.clone());
            format!("[MASKED:{kind}]")
        });
    }
    for (kind, r) in &k.tail {
        let whole = text.clone();
        text = r.sub(&whole, |m| {
            let value = m.g(2).trim_matches(['"', '\'', '\\']);
            let (start, at) = (m.span(1).map_or(0, |s| s.0), m.span(2).map_or(0, |s| s.0));
            if value.is_empty() || k.mask.is(value) || kind == "assignment" && program_text(k, &whole, start, at, plain) {
                return m.whole().to_owned();
            }
            found.insert(kind.clone());
            format!("{}[MASKED:{kind}]", m.g(1))
        });
    }
    if clean && !budget::quiet() { Err(NotLooked) } else { Ok((text, found)) }
}

/// Each text of a value covered; the whole value under a name like a password's.
pub fn mask_value(value: &Value, key: Option<&str>) -> Result<Value, NotLooked> {
    let k = KINDS.as_ref().ok_or(NotLooked)?;
    let empty = value.is_null() || value.is_boolean() || value.as_str() == Some("");
    if !empty && key.is_some_and(|n| k.field.is(n)) {
        return Ok("[MASKED:field]".into());
    }
    Ok(match value {
        Value::String(t) => mask(t, false)?.0.into(),
        Value::Array(a) => Value::Array(a.iter().map(|v| mask_value(v, None)).collect::<Result<_, _>>()?),
        Value::Object(o) => Value::Object(o.iter().map(|(n, v)| Ok((mask(n, false)?.0, mask_value(v, Some(n))?))).collect::<Result<_, _>>()?),
        other => other.clone(),
    })
}

/// A key that looks issued, not written as an example: many different letters, and not called one.
fn issued(key: &str) -> bool {
    let body = key.rsplit('-').next().filter(|t| t.len() > 15).unwrap_or(key);
    body.chars().collect::<BTreeSet<_>>().len() >= 12 && !key.to_uppercase().contains("EXAMPLE") && !rx!(r"(?i).*(?:0123456789|abcdefgh|12345678).*").is(key)
}

/// More than this is not read for a commit; that it was not is said.
const MOST_READ: usize = 8 * 1024 * 1024;

/// What a commit would put into git.
#[derive(Debug, PartialEq)]
pub enum Commit {
    /// the line makes no commit
    None,
    Clean,
    /// file and kind of key
    Keys(Vec<(String, String)>),
    NotLooked(&'static str),
}

/// The lines a `git commit` of this line would add, also what a `git add` before it brings in: is an issued key among them?
pub fn commit(line: &Line, cwd: Option<&str>) -> Commit {
    let gits: Vec<(String, Vec<String>, Option<String>)> = line.cmds.iter().filter(|c| c.name == "git").map(|c| {
        let (sub, args) = crate::cmds::git_split(&c.rest);
        (sub, args.iter().map(|w| w.s.clone()).collect(), git_place(&c.rest, cwd))
    }).collect();
    let Some(at) = gits.iter().position(|g| g.0 == "commit") else { return Commit::None };
    let Some(place) = gits.get(at).and_then(|g| g.2.clone()).or_else(|| cwd.map(str::to_owned)) else { return Commit::NotLooked("folder") };
    let Some(k) = KINDS.as_ref() else { return Commit::NotLooked("patterns") };
    let diff = |args: &[&str]| git(&place, &[&["-c", "core.quotepath=off", "diff", "-U0", "--no-color", "--no-ext-diff", "--no-textconv", "--no-renames"], args].concat());
    let mut texts: Vec<(String, String)> = vec![];
    let args = gits.get(at).map_or(&[] as &[String], |g| g.1.as_slice());
    let all = args.iter().any(|a| a == "--all" || rx!("-[a-zA-Z]*a[a-zA-Z]*").is(a) && !a.starts_with("--"));
    let adds: Vec<&String> = gits.get(..at).unwrap_or(&[]).iter().filter(|g| g.0 == "add").flat_map(|g| &g.1).collect();
    let mut asked = vec![diff(&["--cached"])];
    if all || !adds.is_empty() {
        asked.push(diff(&[]));
    }
    for said in asked {
        let Ok(said) = said else { return Commit::NotLooked("git") };
        let mut file = String::new();
        for row in said.unwrap_or_default().lines() {
            if let Some(name) = row.strip_prefix("+++ ") {
                file = name.strip_prefix("b/").unwrap_or(name).to_owned();
            } else if let Some(added) = row.strip_prefix('+') {
                match texts.last_mut().filter(|t| t.0 == file) {
                    Some(t) => t.1.extend(["\n", added]),
                    None => texts.push((file.clone(), added.to_owned())),
                }
            }
        }
    }
    let paths: Vec<&str> = adds.iter().filter(|a| !a.starts_with('-')).map(|a| a.as_str()).collect();
    if !adds.is_empty() {
        let list = [&["ls-files", "-o", "--exclude-standard", "--"], paths.as_slice()].concat();
        let Ok(new) = git(&place, &list) else { return Commit::NotLooked("git") };
        for name in new.unwrap_or_default().lines() {
            let Ok(raw) = crate::host::fs::read(join(&place, name)) else { continue };
            if raw.len() <= MOST_READ && !raw.contains(&0) {
                texts.push((name.to_owned(), String::from_utf8_lossy(&raw).into_owned()));
            }
        }
    }
    if texts.iter().map(|t| t.1.len()).sum::<usize>() > MOST_READ {
        return Commit::NotLooked("too_much");
    }
    let mut found = vec![];
    for (file, text) in &texts {
        for row in text.lines().filter(|r| r.len() >= 20 && rx!(r"(?:AKIA|ASIA|gh[pousr]_|github_pat_|sk-|xox[abprs]-|AIza|npm_|eyJ)").has(py::cut(r, 0, 4_000))) {
            let row = py::cut(row, 0, 4_000);
            found.extend(k.whole.iter().filter(|w| w.0 != "private_key" && w.1.all(row).iter().any(|m| issued(m.whole()))).map(|w| (last(file).to_owned(), w.0.clone())));
        }
        // a key file: the head, then lines of letters that are no example
        if let Some(i) = text.find("PRIVATE KEY-----") {
            let body: String = text.get(i + 16..).unwrap_or("").lines().skip(1).take(3).collect();
            if body.len() > 120 && issued(&body) {
                found.push((last(file).to_owned(), "private_key".into()));
            }
        }
    }
    found.sort();
    found.dedup();
    if !budget::quiet() {
        Commit::NotLooked("too_long")
    } else if found.is_empty() {
        Commit::Clean
    } else {
        Commit::Keys(found)
    }
}
