//! What one second can tell before a release: whose name, which day, which number, which tag. First, because 6.2.0 told a missing address after eight minutes of tests.
use crate::git::Repo;
use std::fs;
use std::path::Path;

/// 7.0.0, 7.0.0-rc.1 to try it first, and what is out there from before: 6.2.0+cld.11, 3.0.0-cld.4.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub base: (u64, u64, u64),
    pub mark: char,
    pub label: String,
    pub serial: u64,
}

fn number(text: &str) -> Option<u64> {
    (!text.is_empty() && text.bytes().all(|c| c.is_ascii_digit()) && (text == "0" || !text.starts_with('0'))).then(|| text.parse().ok()).flatten()
}

pub fn version(text: &str) -> Option<Version> {
    let (base, rest) = match text.find(['+', '-']) {
        Some(at) => (text.get(..at)?, text.get(at..)?),
        None => (text, ""),
    };
    let mut part = base.split('.').map(number);
    let base = (part.next()??, part.next()??, part.next()??);
    if part.next().is_some() {
        return None;
    }
    let Some(mark) = rest.chars().next() else { return Some(Version { base, mark: ' ', label: String::new(), serial: 0 }) };
    let (label, serial) = rest.get(1..)?.split_once('.')?;
    let serial = number(serial).filter(|n| *n > 0)?;
    (!label.is_empty() && label.bytes().all(|c| c.is_ascii_lowercase())).then(|| Version { base, mark, label: label.into(), serial })
}

impl Version {
    /// One to try first: 7.0.0-rc.1
    pub fn first(&self) -> bool {
        self.mark == '-' && self.label == "rc"
    }
    /// Where it stands among the others: 7.0.0-rc.1 before 7.0.0-rc.2 before 7.0.0; the editions of 6.x count as the version they were made of.
    pub fn place(&self) -> ((u64, u64, u64), bool, u64) {
        (self.base, !self.first(), if self.first() { self.serial } else { 0 })
    }
}

/// Is TEXT the name of a version? The five editions share it: no edition has a number of its own any more.
pub fn fits(text: &str) -> Result<Version, String> {
    version(text).filter(|v| v.mark == ' ' || v.first()).ok_or_else(|| format!("{text} is no version: it is written 7.0.0, or 7.0.0-rc.1 for one to try first"))
}

/// Why V cannot come after OTHERS, if it cannot.
pub fn not_above(text: &str, v: &Version, others: &[&str]) -> Option<String> {
    let all: Vec<(&str, Version)> = others.iter().filter_map(|t| Some((*t, version(t)?))).collect();
    if let Some((name, _)) = all.iter().filter(|(_, o)| o.place() >= v.place()).max_by_key(|(_, o)| o.place()) {
        return Some(format!("{text} is not above the versions there are ({name})"));
    }
    let tries = all.iter().filter(|(_, o)| o.first() && o.base == v.base).map(|(_, o)| o.serial).max().unwrap_or(0);
    (v.first() && v.serial != tries + 1).then(|| format!("the next one to try of this version is rc.{}", tries + 1))
}

/// "## 7.0.0+cld.12 (2027-01-07)" -> the version and the day, top first.
fn headings(changelog: &str) -> Vec<(String, Option<String>)> {
    let day = |line: &str| line.split(|c: char| !(c.is_ascii_digit() || c == '-')).find(|w| {
        w.len() == 10 && w.bytes().enumerate().all(|(n, c)| if n == 4 || n == 7 { c == b'-' } else { c.is_ascii_digit() })
    }).map(str::to_string);
    changelog.lines().filter_map(|l| l.strip_prefix("## ")).map(|l| {
        let name = l.trim_start().split(['(', '（', ' ', '\t']).next().unwrap_or("");
        (name.strip_prefix('v').unwrap_or(name).to_string(), day(l))
    }).collect()
}

/// An address that may stand in a public commit.
pub fn public_address(mail: &str) -> bool {
    let mail = mail.to_lowercase();
    let (name, domain) = mail.split_once('@').unwrap_or((&mail, ""));
    !domain.is_empty() && (name.contains("noreply") || nobodys(domain))
}

/// Does a letter to this domain reach nobody: the one GitHub gives to hide an address, or one that can never be.
fn nobodys(domain: &str) -> bool {
    domain.ends_with("users.noreply.github.com") || domain.ends_with(".invalid") || domain == "invalid"
}

/// What was read; the judgement below is made of nothing else.
#[derive(Default, Clone)]
pub struct Seen {
    /// VERSION of the commit: the base version
    pub base: String,
    pub changelog: String,
    /// every tag here, and the commit it stands on
    pub tags: Vec<(String, String)>,
    pub commit: String,
    pub mail: String,
    pub today: String,
    pub changed: Vec<String>,
    /// is the GitHub program there, and has somebody signed in on this computer
    pub github: bool,
}

/// (name, what is wrong) for each thing that is not ready. SKIP: a name that is not looked at; only the tests give one, to see that each one counts.
pub fn judge(text: &str, seen: &Seen, skip: &str) -> Vec<(&'static str, String)> {
    let mut bad = Vec::new();
    let mut tell = |name: &'static str, wrong: Option<String>| {
        if name != skip && let Some(w) = wrong {
            bad.push((name, w));
        }
    };
    tell("account", (!public_address(&seen.mail)).then(|| "git has no name for the release, or one that is not to be public: git config user.email <number>+<name>@users.noreply.github.com".into()));
    tell("github", (!seen.github).then(|| "nobody is signed in to GitHub here: run gh auth login yourself".into()));
    tell("changed", (!seen.changed.is_empty()).then(|| format!("changed and not committed: {}. A release is made of a commit", seen.changed.join(", "))));
    let v = match fits(text) {
        Ok(v) => v,
        Err(why) => {
            tell("version", Some(why));
            return bad;
        }
    };
    let (a, b, c) = v.base;
    tell("base", (seen.base.trim() != format!("{a}.{b}.{c}")).then(|| format!("VERSION of the commit says {}, not {a}.{b}.{c}", seen.base.trim())));
    let heads = headings(&seen.changelog);
    // the text for 7.0.0 stands there already when 7.0.0-rc.1 goes out
    let top = heads.first().map(|h| h.0.as_str()).unwrap_or("nothing");
    tell("changelog", (top != text && top != format!("{a}.{b}.{c}")).then(|| format!("the first heading of CHANGELOG.md is {top}, not {text}")));
    let there = seen.tags.iter().find(|(name, _)| name.strip_prefix('v') == Some(text));
    let again = there.is_some_and(|(_, at)| *at == seen.commit);
    let day = heads.first().and_then(|h| h.1.clone());
    tell("date", day.filter(|d| *d != seen.today && !again && !v.first()).map(|d| format!("CHANGELOG.md says {d}, today is {}", seen.today)));
    tell("tag", there.filter(|_| !again).map(|(name, at)| format!("{name} is there already, on another commit ({})", at.get(..8).unwrap_or(at))));
    // what is out: the tags, and the headings below the top one
    let others: Vec<&str> = heads.iter().skip(1).map(|h| h.0.as_str()).chain(seen.tags.iter().filter_map(|(t, _)| t.strip_prefix('v'))).filter(|t| *t != text).collect();
    tell("number", not_above(text, &v, &others).filter(|_| !again));
    bad
}

pub fn look(repo: &Repo, rev: &str) -> Result<Seen, String> {
    let commit = repo.commit(rev)?;
    // "name <mail> 1767300000 +0800": the address, and the day where this computer stands
    let who = repo.git(&["var", "GIT_COMMITTER_IDENT"]).unwrap_or_default();
    let mail = who.split_once('<').and_then(|(_, r)| r.split_once('>')).map(|(m, _)| m.to_string()).unwrap_or_default();
    let mail = if repo.git(&["config", "user.email"]).is_ok_and(|m| !m.trim().is_empty()) { mail } else { String::new() }; // git makes one up when none is set
    let tags = repo.git(&["for-each-ref", "refs/tags", "--format=%(refname:short) %(objectname) %(*objectname)"])?.lines().filter_map(|l| {
        let mut w = l.split(' ');
        let (name, own, of) = (w.next()?, w.next()?, w.next().unwrap_or(""));
        Some((name.to_string(), if of.is_empty() { own } else { of }.to_string()))
    }).collect();
    let changed = repo.git(&["status", "--porcelain", "--untracked-files=no"])?.lines().filter_map(|l| l.get(3..).map(str::to_string)).collect();
    Ok(Seen { base: repo.show(&commit, "VERSION").unwrap_or_default(), changelog: repo.show(&commit, "CHANGELOG.md").unwrap_or_default(), tags, commit, mail,
        today: today(repo), changed, github: signed_in() })
}

fn today(repo: &Repo) -> String {
    // git knows the time zone of this computer; the standard library does not
    let who = repo.git(&["-c", "user.name=x", "-c", "user.email=x@example.com", "var", "GIT_COMMITTER_IDENT"]).unwrap_or_default();
    let mut word = who.trim().rsplit(' ');
    let (zone, secs) = (word.next().unwrap_or("+0000"), word.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0));
    let part = |at: std::ops::Range<usize>| zone.get(at).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let off = (part(1..3) * 60 + part(3..5)) * 60 * if zone.starts_with('-') { -1 } else { 1 };
    day((secs + off).div_euclid(86400))
}

/// Days since 1970 -> 2027-01-07 (the days algorithm of Howard Hinnant, public domain)
fn day(days: i64) -> String {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{month:02}-{:02}", yoe + era * 400 + i64::from(month <= 2), doy - (153 * mp + 2) / 5 + 1)
}

/// Only whether the file of gh is there; nothing of it is read. Whether GitHub still takes it is known at the push.
fn signed_in() -> bool {
    let env = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty());
    let home = || env("HOME").or_else(|| env("USERPROFILE")).map(|h| Path::new(&h).join(".config/gh"));
    let folder = env("GH_CONFIG_DIR").map(Into::into).or_else(|| env("AppData").map(|a| Path::new(&a).join("GitHub CLI"))).or_else(home);
    env("GH_TOKEN").is_some() || env("GITHUB_TOKEN").is_some() || folder.is_some_and(|f| fs::metadata(f.join("hosts.yml")).is_ok_and(|m| m.len() > 0))
}

/// The next version: VERSION when nothing above it is out, else one more than the highest. TRY: the next one to try of it.
pub fn next(seen: &Seen, first: bool) -> Result<String, String> {
    let out: Vec<Version> = headings(&seen.changelog).into_iter().skip(1).map(|h| h.0).chain(seen.tags.iter().filter_map(|(t, _)| t.strip_prefix('v').map(str::to_string))).filter_map(|t| version(&t)).collect();
    let own = version(seen.base.trim()).ok_or("VERSION of the commit is no version")?.base;
    let base = match out.iter().filter(|v| !v.first()).map(|v| v.base).max() {
        Some((a, b, c)) if (a, b, c) >= own => (a, b, c + 1),
        _ => own,
    };
    let tries = out.iter().filter(|v| v.first() && v.base == base).map(|v| v.serial).max().unwrap_or(0);
    let name = format!("{}.{}.{}", base.0, base.1, base.2);
    Ok(if first { format!("{name}-rc.{}", tries + 1) } else { name })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn good() -> Seen {
        Seen {
            base: "7.0.0\n".into(), changelog: "# log\n## 7.0.0 (2027-01-07)\n### a\n## 6.2.0 (2027-01-02)\n".into(),
            tags: vec![("v6.2.0+cld.11".into(), "a".into()), ("v3.0.0-cld.4".into(), "b".into()), ("v6.2.0+cdx.23".into(), "c".into()), ("v6.2.0".into(), "d".into())],
            commit: "e".into(), mail: "noreply@example.com".into(), today: "2027-01-07".into(), changed: vec![], github: true,
        }
    }

    type Change = fn(&mut Seen);
    /// Each thing that is looked at, the change that makes it wrong, and the version asked for.
    fn wrong() -> Vec<(&'static str, &'static str, Change)> {
        vec![
            ("account", "7.0.0", |s| s.mail = "somebody@example.com".into()),
            ("account", "7.0.0", |s| s.mail.clear()),
            ("github", "7.0.0", |s| s.github = false),
            ("changed", "7.0.0", |s| s.changed = vec!["VERSION".into()]),
            ("version", "7.0.0+cld.12", |_| ()),
            ("version", "7.0.0-cld.12", |_| ()),
            ("version", "7.0.0-rc.0", |_| ()),
            ("base", "7.0.0", |s| s.base = "6.2.0".into()),
            ("changelog", "7.0.0", |s| s.changelog = "## 6.2.0\n".into()),
            ("date", "7.0.0", |s| s.today = "2027-01-08".into()),
            ("tag", "7.0.0", |s| s.tags.push(("v7.0.0".into(), "other".into()))),
            ("number", "7.0.0", |s| s.tags.push(("v7.0.1".into(), "x".into()))),
            ("number", "7.0.0", |s| s.tags.push(("v7.0.0+cld.1".into(), "x".into()))),
            ("number", "7.0.0-rc.2", |_| ()),
            ("number", "7.0.0-rc.1", |s| s.tags.push(("v7.0.0-rc.2".into(), "x".into()))),
        ]
    }

    #[test]
    fn ready_and_each_thing_that_is_wrong() {
        assert_eq!(judge("7.0.0", &good(), ""), []);
        assert_eq!(judge("7.0.0-rc.1", &Seen { today: "2027-01-05".into(), ..good() }, ""), [], "one to try goes out before the day of the release");
        for (name, text, change) in wrong() {
            let mut seen = good();
            change(&mut seen);
            let bad = judge(text, &seen, "");
            assert!(bad.iter().any(|b| b.0 == name), "{name} {text}: {bad:?}");
            assert_ne!(judge(text, &seen, name), bad, "{name} taken out: nobody sees it");
        }
        let mut again = good(); // the same release once more, a day later
        again.tags.push(("v7.0.0".into(), "e".into()));
        again.today = "2027-01-08".into();
        assert_eq!(judge("7.0.0", &again, ""), []);
        assert_eq!((next(&good(), false), next(&good(), true)), (Ok("7.0.0".into()), Ok("7.0.0-rc.1".into())));
        again.tags.push(("v7.0.1-rc.1".into(), "f".into()));
        assert_eq!((next(&again, false), next(&again, true)), (Ok("7.0.1".into()), Ok("7.0.1-rc.2".into())));
    }

    /// The rule of ds_version.py and agy_version.py of 6.2.0, with their answers (tests/make_questions.py); where ours is another, the question says why.
    #[test]
    fn the_version_rules_of_6() {
        let all: Vec<serde_json::Value> = serde_json::from_str(include_str!("../tests/data/versions.json")).unwrap();
        for q in &all {
            let word = |k: &str| q.get(k).and_then(serde_json::Value::as_str).unwrap_or("");
            let list = |k: &str| q.get(k).and_then(serde_json::Value::as_array).into_iter().flatten().filter_map(serde_json::Value::as_str);
            let mut seen = good();
            seen.base = word("base").into();
            seen.changelog = list("heads").map(|h| format!("## {h} (2027-01-07)\n")).collect();
            seen.tags = list("tags").map(|t| (t.into(), "a".into())).collect();
            let bad = judge(word("version"), &seen, "");
            let want = (q.get("fine") == Some(&true.into())) != q.get("changed").is_some();
            assert_eq!(bad.is_empty(), want, "{q}: {bad:?}");
        }
    }

    #[test]
    fn whose_address_may_be_seen() {
        for (domain, fine) in [("users.noreply.github.com", true), ("example.invalid", true), ("invalid", true), ("example.com", false), ("github.com", false), ("", false)] {
            assert_eq!(nobodys(domain), fine, "{domain}");
        }
        for (mail, fine) in [("noreply@example.com", true), ("NoReply@example.com", true), ("somebody@example.com", false), ("noreply", false), ("", false)] {
            assert_eq!(public_address(mail), fine, "{mail}");
        }
        assert!(public_address("somebody@example.invalid"), "the domain is asked too");
    }

    #[test]
    fn days() {
        assert_eq!((day(0), day(20_823), day(19_782)), ("1970-01-01".into(), "2027-01-05".into(), "2024-02-29".into()));
        assert_eq!(headings("## 5.0.0 — 2026-12-12\n## v1.1.0（2026-11-14）\n## x\n"), [("5.0.0".to_string(), Some("2026-12-12".to_string())), ("1.1.0".into(), Some("2026-11-14".into())), ("x".into(), None)]);
    }
}
