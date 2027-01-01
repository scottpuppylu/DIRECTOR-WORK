//! The one door: an action goes in, every rule that speaks about it comes out.
use crate::decide::{Ask, Call, Hit, Line, decide};
use crate::deletes::{self, Kept, Places, Stop};
use crate::lex::strip_heredocs;
use crate::mask::{self, Commit};
use crate::paths::{arg_path, rule_path};
use crate::rule::{Decision, Profile, Rules, TABLE};
use crate::world;
use crate::writes::Own;
use kit::{Action, Check, Facts, Fields, Finding, Kind, Moment, Verdict, Weight};
use rules::re as rx;
use rules::re::budget;
use serde_json::{Value, json};
use std::rc::Rc;

/// Room for a line that is nested deeper than anyone writes; what is deeper is refused before it gets here.
const STACK: usize = 256 * 1024 * 1024;
const DEEPEST: usize = 300;

/// How many brackets stand open at once. Nobody writes hundreds; reading them costs more with every one.
fn too_deep(line: &str) -> bool {
    let mut open = 0usize;
    line.chars().any(|c| {
        match c {
            '(' | '{' => open += 1,
            ')' | '}' => open = open.saturating_sub(1),
            _ => {}
        }
        open > DEEPEST
    })
}

pub struct Guard {
    rules: Result<Rules, String>,
    profile: Profile,
    own: Own,
}

impl Guard {
    /// `files`: what the check itself is made of, which no one changes without a yes.
    pub fn new(profile: Profile, files: &[String]) -> Guard {
        Guard::with(TABLE, profile, files)
    }

    /// The same with a table of its own: what the tests leave a rule out with.
    pub fn with(table: &str, profile: Profile, files: &[String]) -> Guard {
        let name = |f: &String| crate::paths::name_of(f).to_lowercase();
        let own = Own { files: files.iter().map(|f| rule_path(f, None)).collect(), names: files.iter().map(name).collect(), copies: vec![] };
        Guard { rules: Rules::read(table).map_err(|e| e.join("; ")), profile, own }
    }
}

/// What the working thread hands back.
struct Seen {
    hits: Vec<Hit>,
    /// the delete of this action: its files have a second name, or why it stops
    delete: Option<Result<Vec<Kept>, Stop>>,
    /// what a commit of this action would put into git
    commit: Commit,
    unchecked: Vec<String>,
}

fn call(action: &Action) -> Call {
    let raw = &action.raw["tool_input"];
    let mut input = if raw.is_object() { raw.clone() } else { json!({}) };
    let tool = match (action.kind, action.shell.as_str()) {
        (Kind::Shell, shell) => {
            input["command"] = Value::from(action.line.as_str());
            if shell == "powershell" { "PowerShell" } else { "Bash" }
        }
        (Kind::Write, _) => "Write",
        (Kind::Read, _) => "Read",
        _ => action.tool.as_str(),
    };
    Call { tool: tool.to_owned(), mcp_tool: None, input, cwd: Some(action.cwd.to_string_lossy().into_owned()) }
}

/// `git reset --hard` by itself, and git says no tracked file is changed: nothing is lost.
fn resets_nothing(call: &Call) -> bool {
    let line = call.line().unwrap_or("");
    let Some(m) = rx!(r"\s*git(?:\s+-C\s+([^\s;&|]+))?\s+reset\s+--hard(?:\s+HEAD)?\s*").full(line) else { return false };
    let here = call.cwd.as_deref();
    let place = m.get(1).map_or_else(|| here.unwrap_or(".").to_owned(), |p| arg_path(p, here));
    matches!(world::git(&place, &["status", "--porcelain", "--untracked-files=no"]), Ok(Some(t)) if t.is_empty())
}

impl Guard {
    fn see(&self, rules: &Rules, action: &Action) -> Seen {
        world::start();
        budget::stopped();
        let ask = Ask { rules, profile: self.profile, own: &self.own, full: None, earlier: &[], digest: Rc::new(|_| None) };
        let whole = call(action);
        let names = matches!(action.kind, Kind::Write | Kind::Read) && !action.files.is_empty();
        let (mut hits, mut line): (Vec<Hit>, Option<Line>) = (vec![], None);
        if names {
            // a patch may write many files: each is asked about
            for file in &action.files {
                let mut one = whole.clone();
                one.input["file_path"] = Value::from(file.as_str());
                for hit in decide(&ask, &one).0 {
                    if !hits.contains(&hit) {
                        hits.push(hit);
                    }
                }
            }
        } else {
            (hits, line, _) = decide(&ask, &whole);
        }
        if hits.iter().any(|h| h.rule == "D02") && resets_nothing(&whole) {
            hits.retain(|h| h.rule != "D02");
        }
        let mut delete = None;
        let stops = hits.iter().filter(|h| h.decision >= Decision::Look && h.rule != "G10").count();
        if let Some((line, rule)) = line.as_ref().filter(|_| hits.iter().any(|h| h.rule == "G10")).zip(rules.rules.iter().find(|r| r.id == "G10")) {
            let places = Places::read(action.project.as_deref());
            let home = rule_path(&world::home_dir(), None);
            let plan = deletes::plan(line, rule, whole.cwd.as_deref().unwrap_or("."), &home, &places);
            // nothing is put aside for an action that stops anyway
            delete = Some(match plan {
                Ok(_) if stops > 0 => Ok(vec![]),
                Ok(_) if !budget::quiet() => Err(Stop { code: "delete.not_read", what: String::new() }),
                Ok(takes) => deletes::keep(&takes),
                Err(why) => Err(why),
            });
        }
        let commit = line.as_ref().map_or(Commit::None, |l| mask::commit(l, whole.cwd.as_deref()));
        Seen { hits, delete, commit, unchecked: budget::stopped() }
    }
}

fn weight(d: Decision) -> Weight {
    match d {
        Decision::None => Weight::Note,
        Decision::Remind => Weight::Warn,
        Decision::Look | Decision::Ask => Weight::Ask,
        Decision::Deny => Weight::Deny,
    }
}

impl Check for Guard {
    fn name(&self) -> &'static str {
        "guard"
    }

    fn look(&self, action: &Action, facts: &dyn Facts) -> Verdict {
        if action.moment != Moment::Before {
            return Verdict::Clear;
        }
        let rules = match &self.rules {
            Ok(r) => r,
            Err(why) => return Verdict::NotChecked { why: format!("rules.broken {why}"), dangerous: true },
        };
        if too_deep(&action.line) && too_deep(&strip_heredocs(&action.line)) {
            return Verdict::NotChecked { why: "guard.too_deep".into(), dangerous: true };
        }
        // WASM has no threads: the same work on the one stack there is
        #[cfg(target_arch = "wasm32")]
        let seen: Result<Result<Seen, ()>, String> = Ok(Ok(self.see(rules, action)));
        #[cfg(not(target_arch = "wasm32"))]
        let seen = std::thread::scope(|s| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, || self.see(rules, action)).map(std::thread::ScopedJoinHandle::join));
        let seen = match seen {
            Ok(Ok(seen)) => seen,
            Ok(Err(_)) => return Verdict::NotChecked { why: "guard.broke".into(), dangerous: true },
            Err(e) => return Verdict::NotChecked { why: format!("guard.no_thread {e}"), dangerous: true },
        };
        let mut out = vec![];
        for hit in &seen.hits {
            let category = rules.rules.iter().find(|r| r.id == hit.rule).map_or("guard", |r| r.category.as_str());
            let mut fields = Fields::from([("by".to_owned(), hit.matched.split(' ').next().unwrap_or("").to_owned())]);
            if !hit.how.is_empty() {
                fields.insert("how".into(), hit.how.into());
            }
            let (mut code, mut weight) = (category.to_owned(), weight(hit.decision));
            if hit.decision == Decision::Look {
                fields.insert("once".into(), "yes".into());
            }
            match seen.delete.as_ref().filter(|_| hit.rule == "G10") {
                Some(Ok(kept)) => {
                    if kept.is_empty() {
                        continue; // nothing is lost
                    }
                    (code, weight) = ("delete.kept".into(), Weight::Note);
                    fields.insert("files".into(), kept.iter().map(|k| k.files).sum::<usize>().to_string());
                    fields.insert("bin".into(), kept.first().map_or_else(String::new, |k| k.bin.clone()));
                    for k in kept {
                        let data = json!({"bin": k.bin, "size": k.size, "files": k.files});
                        if let Err(why) = facts.add(&action.session, &action.agent, "file.binned", &k.from, data) {
                            // the list in the bin has it, so it can still be put back; that it is not in the record is said
                            fields.insert("not_recorded".into(), why);
                        }
                    }
                }
                Some(Err(stop)) => {
                    code = stop.code.into();
                    if !stop.what.is_empty() {
                        fields.insert("file".into(), stop.what.clone());
                    }
                }
                None => {}
            }
            out.push(Finding { rule: hit.rule.clone(), weight, code, fields });
        }
        match &seen.commit {
            Commit::None | Commit::Clean => {}
            Commit::Keys(keys) => {
                let names = |k: fn(&(String, String)) -> &String| keys.iter().map(k).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ");
                let fields = Fields::from([("files".to_owned(), names(|k| &k.0)), ("kinds".to_owned(), names(|k| &k.1))]);
                out.push(Finding { rule: "G51".into(), weight: Weight::Deny, code: "secret.in_commit".into(), fields });
            }
            // said, so that it never looks as if nothing was found
            Commit::NotLooked(why) => out.push(Finding { rule: "G51".into(), weight: Weight::Warn, code: "secret.commit_not_looked".into(), fields: Fields::from([("why".to_owned(), (*why).to_owned())]) }),
        }
        if !seen.unchecked.is_empty() && !out.iter().any(|f: &Finding| f.weight >= Weight::Ask) {
            return Verdict::NotChecked { why: format!("guard.too_long {}", seen.unchecked.len()), dangerous: true };
        }
        if out.is_empty() { Verdict::Clear } else { Verdict::Found(out) }
    }
}
