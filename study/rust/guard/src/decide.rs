//! One call against all the rules: everything that speaks about it, not only the first.
use crate::cmds::{commands_and_scripts, is_in, no_dups, resolve_names};
use crate::code::inline_writes;
use crate::paths::{cwd as here, join, last, path_word_hit, rule_path};
use crate::ps_shown::ps_shown;
use crate::rule::{Decision, Match, Profile, Rule, Rules, fed_text, matched_text, mcp_action, mcp_match, path_match, shell_match};
use crate::sh_shown::sh_shown;
use crate::tables::{PATH_FIELDS, SHELL_TOOLS, WRITE_TOOLS};
use crate::traced::{Digest, EARLIER, Files, Hit as Shown, Look};
use crate::word::{Args, Cmd, Shell, Word};
use crate::world::home_dir;
use crate::writes::{Own, commits_own, put_in_targets, redirect_targets, script_redirects, self_write, writes_to};
use rules::re;
use rules::re::{I, S, made};
use serde_json::Value;
use std::collections::BTreeMap;
use std::rc::Rc;

/// A line PowerShell would read.
const PS_LINE: &str = r"(?i)\$env:|(?:^|[\s;|({])(?:get|set|remove|new|copy|move|invoke|start|stop|write|import|export|out|select|where|foreach|test|convertfrom|convertto|clear|rename|add)-[a-z]+(?![\w-])";

/// A tool about to run, in the names the rules use.
#[derive(Clone, Debug, Default)]
pub struct Call {
    pub tool: String,
    /// the connector's tool, when it was read as a shell line
    pub mcp_tool: Option<String>,
    pub input: Value,
    pub cwd: Option<String>,
}

impl Call {
    pub fn text(&self, key: &str) -> Option<&str> {
        self.input[key].as_str()
    }
    pub fn line(&self) -> Option<&str> {
        self.text("command").filter(|_| is_in(SHELL_TOOLS, &self.tool))
    }
    pub fn shell(&self) -> Shell {
        if self.tool == "PowerShell" { Shell::Ps } else { Shell::Bash }
    }

    /// `call_mcp_tool` as the tool it calls, and a connector's `command` as a shell line.
    pub fn read(self) -> Call {
        self.inner_tool().as_shell()
    }

    fn inner_tool(self) -> Call {
        let (true, Some(given)) = (self.tool == "call_mcp_tool", self.input.as_object()) else { return self };
        let named: BTreeMap<String, &Value> = given.iter().map(|(k, v)| (re!("[^a-z]").sub(&k.to_lowercase(), |_| String::new()), v)).collect();
        let inner = ["arguments", "args", "input"].iter().find_map(|k| named.get(*k)).map_or(Value::Null, |v| v.as_str().map_or_else(|| (*v).clone(), |t| serde_json::from_str(t).unwrap_or_default()));
        let name = |long: &str, short: &str| {
            let said = |k: &str| named.get(k).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned)).filter(|t| !t.is_empty() && t != "null" && t != "false");
            rules::py::strip(&said(long).or_else(|| said(short)).unwrap_or_else(|| "unknown".into())).to_owned()
        };
        let tool = format!("mcp__{}__{}", name("servername", "server"), name("toolname", "tool"));
        Call { tool, input: if inner.is_object() { inner } else { Value::Object(serde_json::Map::new()) }, ..self }
    }

    fn as_shell(self) -> Call {
        let (true, Some(line)) = (self.tool.starts_with("mcp__"), self.text("command")) else { return self };
        let mut line = line.to_owned();
        let args: Option<Vec<&str>> = self.input["args"].as_array().and_then(|a| a.iter().map(Value::as_str).collect());
        for w in args.into_iter().flatten() {
            line.push(' ');
            line += &if re!(r"[^\w./:=@%+,-]").has(w) { crate::cmds::shell_quote(w) } else { w.to_owned() };
        }
        let named = self.text("shell").unwrap_or("").to_lowercase();
        let ps = re!("powershell|pwsh").has(&named) || named.is_empty() && re!(PS_LINE).has(&line);
        let folder = ["cwd", "workdir", "working_directory", "workingDirectory"].iter().find_map(|k| self.text(k).filter(|t| !t.is_empty())).map(str::to_owned);
        let cwd = folder.map(|f| join(&self.cwd.clone().unwrap_or_else(here), &f)).or(self.cwd.clone());
        let mut input = self.input.clone();
        input["command"] = line.into();
        Call { mcp_tool: Some(self.tool), tool: if ps { "PowerShell" } else { "Bash" }.into(), input, cwd }
    }
}

/// A rule that speaks about the call.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub decision: Decision,
    pub rule: String,
    /// what it spoke about, without values
    pub matched: String,
    /// how sure: "" seen, "guessed" the path is worked out when it runs, "unknown" what is read is known only then, "earlier" an earlier call wrote a secret there
    pub how: &'static str,
}

impl Hit {
    pub fn new(decision: Decision, rule: &str, matched: &str) -> Hit {
        // never a value: what stands behind `=` may be a key
        let line = rules::py::split(matched).join(" ");
        let text = line.split_once('=').map_or(line.clone(), |(k, _)| format!("{k}=***"));
        Hit { decision, rule: rule.to_owned(), matched: rules::py::head(&text, 80), how: "" }
    }
    fn how(self, how: &'static str) -> Hit {
        Hit { how, ..self }
    }
}

/// What the rules are asked with.
pub struct Ask<'a> {
    pub rules: &'a Rules,
    pub profile: Profile,
    pub own: &'a Own,
    /// the whole line, when `call` holds only the part that is left to be asked about
    pub full: Option<&'a str>,
    /// files an earlier call wrote a secret into: path, rule, mark of the text
    pub earlier: &'a [(String, String, String)],
    pub digest: Digest,
}

/// Everything a line is, read once for all the rules.
pub struct Line {
    pub shell: Shell,
    /// with the names of commands written out
    pub text: String,
    pub cmds: Vec<Cmd>,
    pub scripts: Vec<String>,
    pub unresolved: Option<String>,
    /// where its redirects lead
    pub targets: Vec<Word>,
    /// what its programs write: known, and guessed
    pub inline: Vec<Word>,
    pub guessed: Vec<Word>,
    pub source: String,
}

impl Line {
    pub fn read(line: &str, full: Option<&str>, shell: Shell, cwd: Option<&str>) -> Line {
        let (text, unresolved) = resolve_names(line, shell);
        let (cmds, scripts) = commands_and_scripts(&no_dups(&text), shell);
        let mut targets = put_in_targets(redirect_targets(&text, shell), &cmds);
        targets.extend(put_in_targets(script_redirects(&cmds), &cmds));
        let source = full.map_or_else(|| text.clone(), |f| resolve_names(f, shell).0);
        let of_source;
        let all = if source == text {
            &cmds
        } else {
            of_source = crate::writes::line_commands(&source, shell);
            &of_source
        };
        let found = inline_writes(&source, shell, all, cwd);
        let words = |v: Vec<String>| v.into_iter().map(Word::from).collect();
        Line { shell, text, cmds, scripts, unresolved, targets, inline: words(found.exact), guessed: words(found.guessed), source }
    }
}

const NET_SENDS: &str = r"(?i)\.(?:Upload(?:File|String|Data)|PostAsync|PutAsync|SendAsync)(?:TaskAsync|Async)?\(|\[(?:System\.)?IO\.File\]::Read";

/// The secrets the call would show: (for each rule, a hit), whether PowerShell could not be followed, whether all of it went into files.
struct Secrets {
    shown: Vec<Shown>,
    unread: bool,
    sunk: bool,
    pub files: Vec<Files>,
}

fn secrets(ask: &Ask, call: &Call, line: Option<&Line>, secret: &Rc<Vec<Rule>>, home: &str, action: Option<&str>, value: Option<&str>) -> Secrets {
    let mut out = Secrets { shown: vec![], unread: false, sunk: false, files: vec![] };
    if secret.is_empty() {
        return out;
    }
    let cwd = call.cwd.as_deref();
    let look = Look { rules: secret.clone(), cwd: call.cwd.clone(), home: home.to_owned() };
    let files = || Files::new(cwd, ask.earlier, ask.digest.clone());
    for script in line.iter().flat_map(|l| &l.scripts) {
        let mut f = files();
        match ps_shown(script, &look, &mut f, 0) {
            Some(hits) => out.shown.extend(hits),
            None => out.unread = true,
        }
        out.files.push(f);
    }
    let raw = call.line().unwrap_or("");
    let sinks = re!(r">|<<<|\btee\b").has(line.map_or(raw, |l| &l.text));
    if let Some(l) = line.filter(|l| l.shell == Shell::Bash && (sinks || !ask.earlier.is_empty() || re!(r"\bmv\b").has(&l.text))) {
        let mut f = files();
        if let Some((mut hits, sunk)) = sh_shown(&no_dups(&l.text), &look, &mut f) {
            if sinks {
                out.sunk = sunk;
            } else {
                hits.retain(|h| h.text.ends_with(EARLIER));
            }
            out.shown.extend(hits);
        }
        out.files.push(f);
    }
    if !ask.earlier.is_empty() && line.is_none() {
        let content = call.tool == "Grep" && call.text("output_mode") == Some("content");
        let reads = is_in(&["Read", "NotebookRead"], &call.tool) || content || action.is_some_and(|a| a.split('_').any(|w| w == "read"));
        if let Some(v) = value.filter(|_| reads) {
            out.shown.extend(files().get(&[v.into()]));
        }
        if content && out.shown.is_empty() {
            out.shown.extend(files().below_asked(&call.input));
        }
    }
    out
}

/// The command reads something known only when it runs, and the line names a file with keys: counted as a read of it.
fn unknown_read(rule: &Rule, line: &Line, cwd: Option<&str>, home: &str) -> Option<String> {
    rule.shells().filter(|m| !m.path_args.is_empty()).find_map(|m| {
        let reads = |c: &Cmd| m.cmd.iter().any(|p| made(p, I).is_ok_and(|r| r.is(&c.name))) && c.rest.iter().any(|w| w.unknown);
        if line.unresolved.is_none() && !line.cmds.iter().any(reads) {
            return None;
        }
        line.cmds.iter().flat_map(|c| c.rest.iter().flat_map(Word::texts).chain(c.rest.piped.iter().cloned())).find(|a| path_word_hit(&m.path_args, &m.path_except, a, cwd, home)).map(|w| w.s)
    })
}

/// All rules that speak about the call, before what is known about deletes is looked at.
pub fn decide(ask: &Ask, call: &Call) -> (Vec<Hit>, Option<Line>, Vec<Files>) {
    if ask.rules.internal.contains(&call.tool) {
        return (vec![], None, vec![]);
    }
    let call = call.clone().read();
    let cwd = call.cwd.as_deref();
    let line = call.line().map(|l| Line::read(l, ask.full, call.shell(), cwd));
    let value = PATH_FIELDS.iter().find_map(|f| call.text(f).filter(|t| !t.is_empty()));
    let target = value.map(|v| rule_path(v, cwd));
    let mut targets: Vec<String> = target.iter().cloned().collect();
    let pattern = match call.tool.as_str() {
        "Grep" => call.text("glob"),
        "Glob" => call.text("pattern"),
        _ => None,
    };
    if let Some(p) = pattern.filter(|p| !p.is_empty()) {
        targets.push(rule_path(&join(&value.or(cwd).map_or_else(here, str::to_owned), p), cwd));
    }
    let home = rule_path(&home_dir(), None);
    let mcp_tool = call.mcp_tool.as_deref().unwrap_or(&call.tool);
    let action = mcp_tool.starts_with("mcp__").then(|| mcp_action(mcp_tool));
    let mut hits: Vec<Hit> = vec![];

    let writes = is_in(WRITE_TOOLS, &call.tool);
    let own = ask.own;
    let itself = writes && target.as_ref().is_some_and(|t| own.files.contains(t) || own.copies.iter().any(|n| last(t).to_lowercase() == *n));
    let none: &[Cmd] = &[];
    let g00 = if ask.profile == Profile::Director { Decision::Ask } else { Decision::Deny };
    if itself || line.as_ref().is_some_and(|l| self_write(&l.cmds, own, &[l.targets.as_slice(), &l.inline].concat(), cwd) || commits_own(&l.cmds, own, cwd)) {
        hits.push(Hit::new(g00, "G00", ""));
    } else if let Some(w) = line.iter().flat_map(|l| &l.guessed).find(|w| self_write(none, own, std::slice::from_ref(w), None)) {
        hits.push(Hit::new(g00, "G00", w).how("guessed"));
    }

    let secret: Rc<Vec<Rule>> = Rc::new(ask.rules.rules.iter().filter(|r| r.secret()).cloned().collect());
    let found = secrets(ask, &call, line.as_ref(), &secret, &home, action.as_deref(), value);
    let scripts: &[String] = line.as_ref().map_or(&[], |l| &l.scripts);
    // rules of another kind that speak about what PowerShell shows
    let other = |rule: &Rule| -> Option<bool> {
        if scripts.is_empty() || rule.secret() || !rule.shells().any(|m| m.shown) {
            return None;
        }
        let look = Look { rules: Rc::new(vec![rule.clone()]), cwd: call.cwd.clone(), home: home.clone() };
        let all: Option<Vec<_>> = scripts.iter().map(|s| ps_shown(s, &look, &mut Files::new(cwd, &[], ask.digest.clone()), 0)).collect();
        all.map(|a| a.iter().any(|h| !h.is_empty()))
    };
    let mut fed = vec![];
    if let Some(l) = line.as_ref() {
        if re!(r#"<<|\||@['\"]"#).has(&l.source) {
            let clients: Vec<&str> = ask.rules.rules.iter().flat_map(Rule::shells).filter(|m| m.sql || m.sends).flat_map(|m| m.cmd.iter().map(String::as_str)).collect();
            if !clients.is_empty() && made(&format!(r"(?i)(?<![\w-])(?:{})(?![\w-])", clients.join("|")), 0).is_ok_and(|r| r.has(&l.source)) {
                fed = fed_text(&l.source, l.shell);
            }
        }
        if l.shell == Shell::Ps && re!(NET_SENDS).has(&l.source) {
            fed.push(Cmd { name: ".net".into(), rest: Rc::new(vec![Word::from(l.source.as_str())].into()) });
        }
    }

    for rule in &ask.rules.rules {
        let decision = rule.decision(ask.profile);
        let skipped = || line.as_ref().is_some_and(|l| rule.unless_line.iter().any(|p| made(p, I | S).is_ok_and(|r| r.is(rules::py::strip(&l.text)))));
        if decision == Decision::None || skipped() {
            continue;
        }
        if rule.secret() && (line.is_some() || !found.shown.is_empty()) {
            let seen = |m: &crate::rule::Shelled, r: &Args| (found.unread || !(r.ps && (m.shown || r.text))) && !(found.sunk && m.shown && !r.ps);
            let part = line.iter().flat_map(|l| &l.cmds).find_map(|c| {
                // the rule's first match that fits this command
                rule.shells().find(|m| seen(m, &c.rest) && shell_match(m, &c.name, &c.rest, cwd, &home)).map(|m| matched_text(m, &c.name, &c.rest, cwd, &home))
            });
            let names = rule.shells().any(|m| m.shown && m.path_args.is_empty());
            let part = part.or_else(|| found.shown.iter().find(|h| h.rule == rule.id || h.rule == "name" && names).map(|h| h.text.clone()));
            if let Some(part) = part {
                let how = if part.ends_with(EARLIER) { "earlier" } else { "" };
                hits.push(Hit::new(decision, &rule.id, &part).how(how));
                continue;
            }
        }
        let others = other(rule);
        if others == Some(true) {
            hits.push(Hit::new(decision, &rule.id, ""));
            continue;
        }
        let mut matched: Option<String> = None;
        for m in &rule.matches {
            matched = match m {
                Match::Shell(m) if !rule.secret() => {
                    let more: &[Cmd] = if m.sql || m.sends { &fed } else { &[] };
                    line.iter().flat_map(|l| l.cmds.iter()).chain(more).find(|c| !(others.is_some() && m.shown && c.rest.ps) && shell_match(m, &c.name, &c.rest, cwd, &home)).map(|c| matched_text(m, &c.name, &c.rest, cwd, &home))
                }
                Match::Shell(_) => None,
                Match::Path { tools, globs, except, shell_write } => {
                    let by_line = || line.as_ref().is_some_and(|l| *shell_write && writes_to(globs, except, &l.cmds, &[l.targets.as_slice(), &l.inline].concat(), cwd, &home, &l.text));
                    (path_match(tools, globs, except, &call.tool, &targets, &home) || by_line()).then(String::new)
                }
                Match::Mcp { tools, words } => mcp_match(tools, words, action.as_deref(), &ask.rules.read_only, mcp_tool).then(|| mcp_tool.to_owned()),
            };
            if matched.is_some() {
                break;
            }
        }
        if let Some(text) = matched {
            hits.push(Hit::new(decision, &rule.id, &text));
            continue;
        }
        let Some(l) = line.as_ref() else { continue };
        let guessed = rule.matches.iter().find_map(|m| match m {
            Match::Path { globs, except, shell_write: true, .. } => l.guessed.iter().find(|w| writes_to(globs, except, none, std::slice::from_ref(w), cwd, &home, "")),
            _ => None,
        });
        if let Some(w) = guessed {
            hits.push(Hit::new(decision, &rule.id, w).how("guessed"));
        } else if let Some(w) = rule.secret().then(|| unknown_read(rule, l, cwd, &home)).flatten() {
            hits.push(Hit::new(decision, &rule.id, &w).how("unknown"));
        }
    }
    let dropped: Vec<&String> = ask.rules.rules.iter().filter(|r| hits.iter().any(|h| h.rule == r.id)).flat_map(|r| &r.overrides).collect();
    hits.retain(|h| !dropped.contains(&&h.rule));
    if let Some(name) = line.as_ref().and_then(|l| l.unresolved.as_ref()) {
        hits.push(Hit::new(Decision::Ask, "INDIRECT", name));
    }
    (hits, line, found.files)
}
