//! The rules as data, and whether one speaks about a command, a path or a tool of a connector.
#[allow(unused_imports)]
use crate::host::*;
use crate::cmds::{is_in, path_candidates, positional};
use crate::code::line_segments;
use crate::paths::{arg_path, fits, globs_match, is_dir, last, path_word_hit, rule_path, wild};
use crate::word::{Args, Cmd, Shell, Word};
use crate::world::git;
use crate::writes::git_place;
use rules::py;
use rules::re::{self, I, S};
use rules::{Re, re as rx};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Decision {
    None,
    Remind,
    /// stop once; the same call made again runs
    Look,
    Ask,
    Deny,
}

impl Decision {
    pub fn read(text: &str) -> Option<Decision> {
        Some(match text {
            "none" => Decision::None,
            "remind" => Decision::Remind,
            "look" => Decision::Look,
            "ask" => Decision::Ask,
            "deny" => Decision::Deny,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Decision::None => "none",
            Decision::Remind => "remind",
            Decision::Look => "look",
            Decision::Ask => "ask",
            Decision::Deny => "deny",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Profile {
    Worker,
    Director,
    Cleaner,
}

#[derive(Default, Clone, Debug)]
pub struct Shelled {
    pub cmd: Vec<String>,
    pub args: Vec<Vec<String>>,
    pub args_search: Vec<String>,
    pub word_search: Vec<String>,
    pub arg_search: Vec<String>,
    pub env_search: Vec<String>,
    pub path_args: Vec<String>,
    pub path_except: Vec<String>,
    pub flags: Vec<String>,
    pub not_flags: Vec<String>,
    pub bare: bool,
    pub shown: bool,
    pub sql: bool,
    pub sends: bool,
    pub adds: bool,
}

#[derive(Clone, Debug)]
pub enum Match {
    Shell(Box<Shelled>),
    Path { tools: Vec<String>, globs: Vec<String>, except: Vec<String>, shell_write: bool },
    Mcp { tools: Vec<String>, words: Vec<String> },
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub id: String,
    pub category: String,
    pub worker: Decision,
    pub director: Decision,
    pub matches: Vec<Match>,
    pub unless_line: Vec<String>,
    pub overrides: Vec<String>,
}

impl Rule {
    pub fn decision(&self, profile: Profile) -> Decision {
        match profile {
            Profile::Cleaner if self.category == "delete" => Decision::None,
            Profile::Director => self.director,
            _ => self.worker,
        }
    }
    pub fn shells(&self) -> impl Iterator<Item = &Shelled> {
        self.matches.iter().filter_map(|m| if let Match::Shell(s) = m { Some(&**s) } else { None })
    }
    pub fn secret(&self) -> bool {
        self.category == "secret"
    }
}

#[derive(Clone, Debug)]
pub struct Rules {
    pub rules: Vec<Rule>,
    pub internal: Vec<String>,
    pub read_only: Vec<String>,
    /// server -> the tools of it a question is asked about, though their names only read
    pub mcp_read: BTreeMap<String, Vec<String>>,
}

pub const TABLE: &str = include_str!("../data/rules.json");

fn texts(v: &Value, name: &str, empty: bool) -> Result<Vec<String>, String> {
    let Some(v) = v.get(name) else { return if empty { Ok(vec![]) } else { Err(format!("{name} is missing")) } };
    let all: Option<Vec<String>> = v.as_array().and_then(|a| a.iter().map(|x| x.as_str().filter(|t| !t.is_empty()).map(str::to_owned)).collect());
    all.filter(|a| empty || !a.is_empty()).ok_or(format!("{name} is no list of texts"))
}

fn patterns(v: &Value, name: &str, flags: u32) -> Result<Vec<String>, String> {
    let all = texts(v, name, true)?;
    for p in &all {
        re::made(p, flags).map_err(|e| format!("{name} {p:?} is no regular expression: {e}"))?;
    }
    Ok(all)
}

fn flag(v: &Value, name: &str) -> Result<bool, String> {
    v.get(name).map_or(Ok(false), |x| x.as_bool().ok_or(format!("{name} is not true or false")))
}

fn read_match(v: &Value) -> Result<Match, String> {
    Ok(match v["kind"].as_str() {
        Some("shell") => {
            let args: Option<Vec<Vec<String>>> = v.get("args").map_or(Some(vec![]), |a| a.as_array()?.iter().map(|alts| alts.as_array().filter(|x| !x.is_empty())?.iter().map(|w| w.as_str().map(str::to_lowercase)).collect()).collect());
            Match::Shell(Box::new(Shelled {
                cmd: patterns(v, "cmd", I).and_then(|c| if c.is_empty() { Err("cmd is missing".into()) } else { Ok(c) })?,
                args: args.ok_or("args is no list of lists of words")?,
                args_search: patterns(v, "args_search", 0)?,
                word_search: patterns(v, "word_search", 0)?,
                arg_search: patterns(v, "arg_search", 0)?,
                env_search: patterns(v, "env_search", 0)?,
                path_args: texts(v, "path_args", true)?,
                path_except: texts(v, "path_except", true)?,
                flags: patterns(v, "flags", I)?,
                not_flags: patterns(v, "not_flags", I)?,
                bare: flag(v, "bare")?,
                shown: flag(v, "shown")?,
                sql: flag(v, "sql")?,
                sends: flag(v, "sends")?,
                adds: flag(v, "adds")?,
            }))
        }
        Some("path") => Match::Path { tools: texts(v, "tools", false)?, globs: texts(v, "globs", false)?, except: texts(v, "except", true)?, shell_write: flag(v, "shell_write")? },
        Some("mcp") => {
            let (tools, words) = (texts(v, "tools", true)?, texts(v, "words", true)?);
            if tools.is_empty() && words.is_empty() {
                return Err("neither tools nor words".into());
            }
            Match::Mcp { tools, words }
        }
        _ => return Err("kind is not shell, path or mcp".into()),
    })
}

fn read_rule(v: &Value) -> Result<Rule, String> {
    let id = v["id"].as_str().filter(|i| rx!(r"[GD]\d{2,}").is(i) && *i != "G00").ok_or("the id is not G01, D02 ...")?;
    let of = |who: &str| v["decision"][who].as_str().and_then(Decision::read).filter(|d| *d != Decision::Remind).ok_or(format!("{id}: no decision for {who}"));
    let matches = v["match"].as_array().cloned().unwrap_or_else(|| vec![v["match"].clone()]);
    let matches: Result<Vec<Match>, String> = matches.iter().map(read_match).collect();
    Ok(Rule {
        id: id.to_owned(),
        category: v["category"].as_str().ok_or(format!("{id}: no category"))?.to_owned(),
        worker: of("worker")?,
        director: of("director")?,
        matches: matches.and_then(|m| if m.is_empty() { Err("no match".into()) } else { Ok(m) }).map_err(|e| format!("{id}: {e}"))?,
        unless_line: patterns(v, "unless_line", I | S).map_err(|e| format!("{id}: {e}"))?,
        overrides: texts(v, "overrides", true).map_err(|e| format!("{id}: {e}"))?,
    })
}

impl Rules {
    /// Rules as JSON. A rule that cannot be read makes the whole table unreadable: a rule left out in silence would look like a pass.
    pub fn read(text: &str) -> Result<Rules, Vec<String>> {
        let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| vec![format!("no JSON: {e}")])?;
        let Some(list) = v["rules"].as_array().filter(|r| !r.is_empty() && v["schema_version"] == 1) else { return Err(vec!["schema_version 1 and a list of rules are needed".into()]) };
        let (mut rules, mut wrong): (Vec<Rule>, Vec<String>) = (vec![], vec![]);
        for r in list {
            match read_rule(r) {
                Ok(r) if rules.iter().any(|x| x.id == r.id) => wrong.push(format!("{}: twice", r.id)),
                Ok(r) => rules.push(r),
                Err(e) => wrong.push(e),
            }
        }
        let mut lists = |name: &str| texts(&v, name, true).unwrap_or_else(|e| {
            wrong.push(e);
            vec![]
        });
        let (internal, mut read_only) = (lists("internal_report_tools"), lists("read_only_mcp_prefixes"));
        if v.get("read_only_mcp_prefixes").is_none() {
            read_only = ["get", "list", "read", "search", "query", "status"].map(str::to_owned).to_vec();
        }
        let mut mcp_read = BTreeMap::new();
        for (server, _) in v["mcp_read"].as_object().into_iter().flatten().filter(|(k, _)| *k != "about") {
            match texts(&v["mcp_read"], server, true) {
                Ok(t) => {
                    mcp_read.insert(server.clone(), t);
                }
                Err(e) => wrong.push(e),
            }
        }
        if wrong.is_empty() { Ok(Rules { rules, internal, read_only, mcp_read }) } else { Err(wrong) }
    }

    /// The project's own rules on top: a new number is added, a known number takes the place of the one before it.
    pub fn with(mut self, own: Rules) -> Rules {
        for r in own.rules {
            match self.rules.iter_mut().find(|x| x.id == r.id) {
                Some(x) => *x = r,
                None => self.rules.push(r),
            }
        }
        self.internal.extend(own.internal);
        self.mcp_read.extend(own.mcp_read);
        self
    }
}

// ---------------------------------------------------------------- a command

fn made(p: &str, flags: u32) -> Option<std::sync::Arc<Re>> {
    re::made(p, flags).ok()
}

/// The patterns were tried when the table was read.
fn any_full(patterns: &[String], flags: u32, text: &str) -> bool {
    patterns.iter().any(|p| made(p, flags).is_some_and(|r| r.is(text)))
}

fn any_has(patterns: &[String], text: &str) -> bool {
    patterns.iter().any(|p| made(p, 0).is_some_and(|r| r.has(text)))
}

/// SQL without its literals, where nothing in it could run one.
fn no_literals(text: &str) -> String {
    let runs = rx!(r#"[\\\"`$#]|--|/\*|\b(?i:execute|exec|prepare|perform|eval|query\w*|dblink\w*|sp_executesql|system)\b"#);
    if text.matches('\'').count() % 2 == 1 || runs.has(text) { text.to_owned() } else { rx!("'[^']*'").sub(text, |_| "''".into()) }
}

/// The texts a rule looks into.
fn searched(m: &Shelled, rest: &Args) -> Vec<String> {
    if m.sql {
        return rest.iter().flat_map(Word::and_texts).map(no_literals).collect();
    }
    rest.iter().flat_map(|a| if m.shown { a.and_texts().map(str::to_owned).collect() } else { vec![a.s.clone()] }).collect()
}

/// The texts a line gives to a command: a heredoc, and what `echo` prints into a pipe.
pub fn fed_text(line: &str, shell: Shell) -> Vec<Cmd> {
    let mut out = vec![];
    for (text, bodies) in line_segments(line, shell) {
        let cmds = crate::writes::line_commands(&text, shell);
        let mut told: Vec<String> = bodies.into_iter().map(|b| b.text).collect();
        if text.contains('|') {
            told.extend(cmds.iter().filter(|c| is_in(&["echo", "printf", "write-output"], &c.name)).map(|c| crate::word::join(&c.rest)));
        }
        if !told.is_empty() {
            let told = told.join("\n");
            out.extend(cmds.iter().map(|c| Cmd { name: c.name.clone(), rest: std::rc::Rc::new(vec![Word::from(told.as_str())].into()) }));
        }
    }
    out
}

const KEPT_HERE: &[&str] = &["-i", "-o", "--output", "--output-document", "--cacert", "--cert", "--key", "-E", "--netrc-file", "-K", "--config", "--kubeconfig", "--env-file", "--exclude", "--exclude-from", "--identity-file", "-CAfile", "-cert", "-key", "-out"];

fn kept_text(name: &str) -> &'static [&'static str] {
    match name {
        "wget" => &["-O"],
        "git" => &["-m", "--message", "--author", "--date"],
        "gh" => &["-t", "--title", "-b", "--body", "-n", "--notes", "-d", "--desc", "-R", "--repo"],
        _ => &[],
    }
}

const COPIES: &[&str] = &["scp", "rsync", "rclone", "aws", "gsutil", "azcopy", "s3cmd", "mc", "docker", "podman", "kubectl", "oc"];
const FOLDER_SENDERS: &[&str] = &["scp", "rsync", "rclone", "aws", "gsutil", "azcopy", "s3cmd", "mc"];
const PACKERS: &[&str] = &["tar", "zip", "7z"];

/// What is set before the command on the line, as NAME=value.
fn set_before(rest: &Args) -> Vec<String> {
    let mut out = rest.lead.clone();
    for (k, v) in rest.values.iter().flat_map(|v| v.borrow().clone()) {
        if let Some(one) = v.as_ref().and_then(|v| v.first()).filter(|_| !k.contains(' ')) {
            out.push(format!("{}={one}", k.strip_prefix("env:").unwrap_or(&k)));
        }
    }
    out
}

/// The names of files a sending command takes along.
fn sent_words(name: &str, rest: &Args) -> Vec<Word> {
    let local = rx!(r#"(?i)^['\"]?(?:https?://)?(?:localhost|127\.0\.0\.1|\[::1\])(?=[:/'\"]|$)"#);
    let urls: Vec<&Word> = rest.iter().filter(|w| rx!("(?i)https?://").starts(w).is_some() || local.has(w)).collect();
    if !urls.is_empty() && urls.iter().all(|u| local.has(u)) {
        return vec![];
    }
    let (mut out, mut skip, mut copied): (Vec<Word>, bool, bool) = (vec![], false, false);
    for word in rest.iter() {
        if copied {
            break;
        }
        copied = is_in(COPIES, name) && !skip && rx!(r"(?i)(?!file:)(?:[\w.@-]{2,}:|[a-z][\w+.-]*://)").starts(word).is_some();
        if std::mem::take(&mut skip) {
            continue;
        }
        let (head, sign) = word.split_once('=').map_or((word.s.as_str(), false), |(h, _)| (h, true));
        if is_in(KEPT_HERE, head) || is_in(kept_text(name), head) {
            skip = !sign;
            continue;
        }
        for key in rx!(r"\$\{?(\w+)").all(word) {
            let key = format!("held {}", if rest.ps { key.g(1).to_lowercase() } else { key.g(1).to_owned() });
            let held = rest.values.as_ref().and_then(|v| v.borrow().get(&key).cloned().flatten());
            out.extend(held.into_iter().flatten().map(Word::from));
        }
        let pieces: Vec<String> = if is_in(&["sftp", "ftp", "lftp"], name) { rx!(r"[\s;]+").split(word) } else { word.texts().into_iter().map(|t| t.s).collect() };
        for text in pieces {
            if rx!(r"\s").has(&text) || rx!(r"(?i)(?!file:)[a-z][\w+.-]*://").starts(&text).is_some() {
                continue;
            }
            let mut parts = vec![text.strip_prefix("file://").unwrap_or(&text).to_owned()];
            parts.extend(rx!(r#"[@<=,;'\"{}]+"#).split(&text).into_iter().skip(1));
            if rx!(r"-\w[^-\w]").starts(&text).is_some() {
                parts.push(text.chars().skip(2).collect());
            }
            out.extend(parts.into_iter().filter(|p| !p.is_empty() && !p.starts_with('-') && rx!(r"[\w.-]{2,}:").starts(p).is_none()).map(Word::from));
        }
    }
    out.extend(rest.fed.iter().flat_map(|c| path_candidates(&c.name, &c.rest)));
    out.extend(rest.piped.iter().cloned());
    out
}

const IN_FOLDERS: &[&str] = &["**/.env", "**/.env.*", "**/.envrc", "**/id_rsa", "**/id_ecdsa", "**/id_ed25519", "**/.aws/credentials", "**/.git-credentials", "**/.pypirc", "**/.netrc", "**/_netrc", "**/.claude/.credentials.json", "**/credentials.json"];
const PLAIN_COPY: &[&str] = &["**/.env.example", "**/.env.sample", "**/.env.template", "**/.env.dist"];

/// The files with keys in a folder, four levels deep, at most 3000 names.
fn secrets_below(folder: &str, home: &str) -> Vec<String> {
    let (mut found, mut left) = (vec![], 3000i32);
    let mut todo = std::collections::VecDeque::from([(crate::host::PathBuf::from(folder), 0)]);
    while let Some((here, deep)) = todo.pop_front().filter(|_| left > 0) {
        let Ok(list) = crate::host::fs::read_dir(&here) else { continue };
        let mut entries: Vec<_> = list.flatten().collect();
        entries.sort_by_key(crate::host::fs::DirEntry::file_name);
        for e in entries {
            left -= 1;
            let (name, path) = (e.file_name().to_string_lossy().into_owned(), e.path());
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if deep < 3 && !is_in(&[".git", "node_modules", ".venv", "venv", "site-packages", "__pycache__"], &name) {
                    todo.push_back((path, deep + 1));
                }
            } else {
                let path = path.to_string_lossy().into_owned();
                if globs_match(IN_FOLDERS, PLAIN_COPY, &rule_path(&path, None), home) {
                    found.push(path);
                }
            }
        }
    }
    found
}

/// Does the command send a folder with a file of keys in it?
fn sent_folder(name: &str, rest: &Args, cwd: Option<&str>, home: &str) -> bool {
    let packed: Vec<Word> = rest.fed.iter().filter(|c| is_in(PACKERS, &c.name)).flat_map(|c| path_candidates(&c.name, &c.rest)).collect();
    let words = if !packed.is_empty() {
        packed
    } else if is_in(FOLDER_SENDERS, name) {
        sent_words(name, rest)
    } else {
        return false;
    };
    let Some(cwd) = cwd else { return false };
    let text: Vec<&Word> = rest.fed.iter().flat_map(|c| c.rest.iter()).chain(rest.iter()).collect();
    let left_out: Vec<String> = text
        .iter()
        .enumerate()
        .filter(|(_, w)| rx!(r"-x$|--exclude(?:=|$)").starts(w).is_some())
        .map(|(k, w)| w.split_once('=').map(|(_, v)| v).filter(|v| !v.is_empty()).or_else(|| text.get(k + 1).map(|w| w.s.as_str())).unwrap_or(""))
        .map(|v| last(&v.trim_matches(['\'', '"', '/']).replace('\\', "/")).to_owned())
        .filter(|v| !v.is_empty())
        .collect();
    let folders: std::collections::BTreeSet<String> = words.iter().filter(|w| !wild(w)).map(|w| arg_path(w, Some(cwd))).collect();
    let fold = |t: &str| if crate::paths::WINDOWS { t.to_lowercase().replace('/', "\\") } else { t.to_owned() };
    folders.iter().filter(|f| is_dir(f)).flat_map(|f| secrets_below(f, home)).any(|f| !left_out.iter().any(|p| fits(&fold(crate::paths::name_of(&f)), &fold(p))))
}

/// Does `git add` take a file of keys git would not ignore?
fn added_secrets(rest: &Args, cwd: Option<&str>, home: &str) -> bool {
    let Some(folder) = git_place(rest, cwd) else { return false };
    let (_, words) = crate::cmds::git_split(rest);
    let (flags, named): (Vec<&Word>, Vec<&Word>) = words.iter().partition(|w| w.starts_with('-'));
    let force = flags.iter().any(|w| **w == "--force" || rx!("-[A-Za-z]*f[A-Za-z]*").is(w));
    let mut places: Vec<String> = named.iter().map(|w| arg_path(Some(w.trim_end_matches('*')).filter(|t| !t.is_empty()).unwrap_or("."), Some(&folder))).collect();
    if places.is_empty() && flags.iter().any(|w| **w == "--all" || rx!("-[A-Za-z]*A[A-Za-z]*").is(w)) {
        places.push(folder.clone());
    }
    places.iter().filter(|p| is_dir(p)).flat_map(|p| secrets_below(p, home)).any(|f| {
        matches!(git(&folder, &["ls-files", "--error-unmatch", "--", &f]), Ok(None)) && (force || matches!(git(&folder, &["check-ignore", "-q", "--", &f]), Ok(None)))
    })
}

fn sent_environment(rest: &Args) -> bool {
    rest.fed.iter().any(|c| is_in(&["env", "printenv", "set"], &c.name) && c.rest.is_empty() || is_in(&["get-childitem", "gci", "dir", "ls"], &c.name) && c.rest.iter().any(|x| rx!(r"(?i)env:[\\/]?").is(x)))
}

pub fn shell_match(m: &Shelled, name: &str, rest: &Args, cwd: Option<&str>, home: &str) -> bool {
    if !any_full(&m.cmd, I, name) {
        return false;
    }
    let words = positional(name, rest);
    if words.len() < m.args.len() || m.args.iter().zip(&words).any(|(alts, w)| !alts.contains(w)) || m.bare && !rest.is_empty() {
        return false;
    }
    if words.len() < m.args_search.len() || m.args_search.iter().zip(&words).any(|(p, w)| !made(p, 0).is_some_and(|r| r.is(w))) {
        return false;
    }
    if !m.word_search.is_empty() && !words.iter().any(|w| any_full(&m.word_search, 0, w)) || !m.arg_search.is_empty() && !searched(m, rest).iter().any(|a| any_has(&m.arg_search, a)) {
        return false;
    }
    if !m.env_search.is_empty() && !set_before(rest).iter().map(String::as_str).chain(rest.iter().filter(|w| w.starts_with("--")).map(|w| w.s.as_str())).any(|a| any_has(&m.env_search, a)) {
        return false;
    }
    let hits = |words: Vec<Word>| words.iter().any(|a| path_word_hit(&m.path_args, &m.path_except, a, cwd, home));
    if m.sends {
        if !m.path_args.is_empty() && !sent_environment(rest) && !hits(sent_words(name, rest)) && !sent_folder(name, rest, cwd, home) {
            return false;
        }
    } else if m.adds {
        if !added_secrets(rest, cwd, home) {
            return false;
        }
    } else if !m.path_args.is_empty() && !hits(path_candidates(name, rest)) {
        return false;
    }
    let hit = |p: &[String]| rest.iter().any(|a| any_full(p, I, a));
    (m.flags.is_empty() || hit(&m.flags)) && !hit(&m.not_flags)
}

/// The part of the command the rule spoke about.
pub fn matched_text(m: &Shelled, name: &str, rest: &Args, cwd: Option<&str>, home: &str) -> String {
    let part = if !m.arg_search.is_empty() {
        let all = searched(m, rest);
        m.arg_search.iter().filter_map(|p| made(p, 0)).find_map(|r| {
            all.iter().find_map(|a| {
                let f = r.search(a)?;
                Some(format!("{}{}", f.whole(), rx!(r"\w*").starts(py::cut(a, f.end(), a.len())).map_or(String::new(), |t| t.whole().to_owned())))
            })
        })
    } else if !m.path_args.is_empty() {
        path_candidates(name, rest).into_iter().find(|a| path_word_hit(&m.path_args, &m.path_except, a, cwd, home)).map(|a| a.s)
    } else if !m.args.is_empty() {
        Some(positional(name, rest).into_iter().take(m.args.len()).collect::<Vec<_>>().join(" "))
    } else {
        m.flags.iter().find_map(|f| rest.iter().find(|a| made(f, I).is_some_and(|r| r.is(a)))).map(|a| a.s.clone())
    };
    py::strip(&format!("{name} {}", part.unwrap_or_default())).to_owned()
}

// ---------------------------------------------------------------- a path, a tool of a connector

pub fn path_match(tools: &[String], globs: &[String], except: &[String], tool: &str, targets: &[String], home: &str) -> bool {
    tools.iter().any(|t| t == tool) && targets.iter().any(|t| !t.is_empty() && globs_match(globs, except, t, home))
}

/// `mcp__server__createPullRequest` -> `create_pull_request`
pub fn mcp_action(tool: &str) -> String {
    let name = tool.rsplit("__").next().unwrap_or(tool);
    let parted = rx!("([a-z0-9])([A-Z])").sub(name, |m| format!("{}_{}", m.g(1), m.g(2)));
    rx!("[^a-z0-9]+").sub(&parted.to_lowercase(), |_| "_".into()).trim_matches('_').to_owned()
}

pub fn mcp_match(tools: &[String], words: &[String], action: Option<&str>, read_only: &[String], tool: &str) -> bool {
    let Some(action) = action else { return false };
    if tools.iter().any(|p| fits(tool, p)) {
        return true;
    }
    let said: Vec<&str> = action.split('_').collect();
    let head = said.first().copied().unwrap_or("");
    let mut named = words.iter().filter(|w| if w.contains('_') { format!("_{action}_").contains(&format!("_{w}_")) } else { said.contains(&w.as_str()) });
    if read_only.iter().any(|r| r == head) {
        return named.any(|w| (action.starts_with(&format!("{w}_")) || action == w) && w.starts_with(&format!("{head}_")));
    }
    named.next().is_some()
}
