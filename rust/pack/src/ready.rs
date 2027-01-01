//! What one second can tell before a release: whose name, which day, which number, which tag. First, because 6.2.0 told a missing address after eight minutes of tests.
use crate::Edition;
use crate::git::Repo;
use std::cmp::Ordering;
use std::fs;
use std::path::Path;
use std::process::Command;

/// 7.0.0, 7.0.0+cld.12, and the old mark 3.0.0-cld.4.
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

/// Is VERSION a name this edition can have?
pub fn fits(edition: &Edition, text: &str) -> Result<Version, String> {
    let v = version(text).filter(|v| v.label == edition.mark && v.mark != '-');
    v.ok_or_else(|| format!("{text} is no version of {}: it is written {}", edition.id, if edition.mark.is_empty() { "7.0.0".into() } else { format!("7.0.0+{}.12", edition.mark) }))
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
    !domain.is_empty() && (name.contains("noreply") || domain.ends_with("users.noreply.github.com") || domain.ends_with(".invalid") || domain == "invalid")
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
pub fn judge(edition: &Edition, text: &str, seen: &Seen, skip: &str) -> Vec<(&'static str, String)> {
    let mut bad = Vec::new();
    let mut tell = |name: &'static str, wrong: Option<String>| {
        if name != skip && let Some(w) = wrong {
            bad.push((name, w));
        }
    };
    tell("account", (!public_address(&seen.mail)).then(|| "git has no name for the release, or one that is not to be public: git config user.email <number>+<name>@users.noreply.github.com".into()));
    tell("github", (!seen.github).then(|| "nobody is signed in to GitHub here: run gh auth login yourself".into()));
    tell("changed", (!seen.changed.is_empty()).then(|| format!("changed and not committed: {}. A release is made of a commit", seen.changed.join(", "))));
    let v = match fits(edition, text) {
        Ok(v) => v,
        Err(why) => {
            tell("version", Some(why));
            return bad;
        }
    };
    let (a, b, c) = v.base;
    tell("base", (seen.base.trim() != format!("{a}.{b}.{c}")).then(|| format!("VERSION of the commit says {}, not {a}.{b}.{c}", seen.base.trim())));
    let heads = headings(&seen.changelog);
    // one change log for all editions: its top heading is the base version; a log of an edition names the edition's version
    let top = heads.first().map(|h| h.0.as_str()).unwrap_or("nothing");
    tell("changelog", (top != text && top != format!("{a}.{b}.{c}")).then(|| format!("the first heading of CHANGELOG.md is {top}, not {text}")));
    let there = seen.tags.iter().find(|(name, _)| name.strip_prefix('v') == Some(text));
    let again = there.is_some_and(|(_, at)| *at == seen.commit);
    let day = heads.first().and_then(|h| h.1.clone());
    tell("date", day.filter(|d| *d != seen.today && !again).map(|d| format!("CHANGELOG.md says {d}, today is {}", seen.today)));
    tell("tag", there.filter(|_| !again).map(|(name, at)| format!("{name} is there already, on another commit ({})", at.get(..8).unwrap_or(at))));
    let others: Vec<(&str, Version)> = heads.iter().map(|h| h.0.as_str()).chain(seen.tags.iter().filter_map(|(t, _)| t.strip_prefix('v')))
        .filter(|t| *t != text).filter_map(|t| Some((t, version(t)?))).filter(|(_, o)| o.label == v.label).collect();
    let high = others.iter().max_by(|x, y| match x.1.serial.cmp(&y.1.serial) {
        Ordering::Equal => x.1.base.cmp(&y.1.base),
        other => other,
    });
    if let Some((name, h)) = high.filter(|_| !again) {
        let wrong = if v.label.is_empty() {
            others.iter().map(|o| o.1.base).max().is_some_and(|m| m >= v.base).then(|| format!("{text} is not above the versions there are ({name})"))
        } else {
            (v.serial != h.serial + 1).then(|| format!("the number after {name} is {}: it goes on by one and never begins again", h.serial + 1))
        };
        tell("serial", wrong);
    }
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
    let who = repo.git(&["-c", "user.name=x", "-c", "user.email=x@x.invalid", "var", "GIT_COMMITTER_IDENT"]).unwrap_or_default();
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

/// The next version of an edition: the highest number there is, and one.
pub fn next(edition: &Edition, seen: &Seen) -> String {
    let all = headings(&seen.changelog).into_iter().map(|h| h.0).chain(seen.tags.iter().filter_map(|(t, _)| t.strip_prefix('v').map(str::to_string)));
    let high = all.filter_map(|t| version(&t)).filter(|v| v.label == edition.mark).map(|v| v.serial).max().unwrap_or(0);
    let base = seen.base.trim();
    if edition.mark.is_empty() { base.into() } else { format!("{base}+{}.{}", edition.mark, high + 1) }
}

/// Runs WORDS, unless they passed on this very commit already. Kept in the .git folder; a tree with changes is never remembered, it is no commit.
pub fn once(repo: &Repo, name: &str, words: &[String]) -> Result<(String, i32), String> {
    let (program, args) = words.split_first().ok_or("once: nothing to run stands behind --")?;
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') {
        return Err("once: --name takes letters, numbers, - and _".into());
    }
    let commit = repo.commit("HEAD")?;
    let clean = || Ok::<bool, String>(repo.git(&["status", "--porcelain"])?.trim().is_empty());
    let folder = repo.git(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let note = Path::new(folder.trim()).join("dw-pack").join(&commit).join(name);
    let said = words.join("\0");
    let was = clean()?;
    if was && fs::read_to_string(&note).is_ok_and(|t| t == said) {
        return Ok((format!("ONCE: OK {name} passed on {} before, not run again", commit.get(..8).unwrap_or("")), 0));
    }
    let code = Command::new(program).args(args).current_dir(&repo.0).status().map_err(|e| format!("{program}: {e}"))?.code().unwrap_or(1);
    let keep = code == 0 && was && clean()? && repo.commit("HEAD")? == commit;
    if keep {
        fs::create_dir_all(note.parent().unwrap_or(&note)).and_then(|()| fs::write(&note, said)).map_err(|e| format!("{}: {e}", note.display()))?;
    }
    Ok((format!("ONCE: {} {name} exit {code}{}", if code == 0 { "OK" } else { "FAIL" }, if code == 0 && !keep { " (not kept: the tree has changes)" } else { "" }), code))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::edition;

    fn good() -> Seen {
        Seen {
            base: "7.0.0\n".into(), changelog: "# log\n## 7.0.0 (2027-01-07)\n### a\n## 6.2.0 (2027-01-02)\n".into(),
            tags: vec![("v6.2.0+cld.11".into(), "a".into()), ("v3.0.0-cld.4".into(), "b".into()), ("v6.2.0+cdx.23".into(), "c".into()), ("v6.2.0".into(), "d".into())],
            commit: "e".into(), mail: "1+x@users.noreply.github.com".into(), today: "2027-01-07".into(), changed: vec![], github: true,
        }
    }

    type Change = fn(&mut Seen);
    /// Each thing that is looked at, the change that makes it wrong, and the version asked for.
    fn wrong() -> Vec<(&'static str, &'static str, Change)> {
        vec![
            ("account", "7.0.0+cld.12", |s| s.mail = "somebody@example.com".into()),
            ("account", "7.0.0+cld.12", |s| s.mail.clear()),
            ("github", "7.0.0+cld.12", |s| s.github = false),
            ("changed", "7.0.0+cld.12", |s| s.changed = vec!["VERSION".into()]),
            ("version", "7.0.0+cdx.12", |_| ()),
            ("version", "7.0.0-cld.12", |_| ()),
            ("version", "7.0.0", |_| ()),
            ("base", "7.0.0+cld.12", |s| s.base = "6.2.0".into()),
            ("changelog", "7.0.0+cld.12", |s| s.changelog = "## 6.2.0\n".into()),
            ("date", "7.0.0+cld.12", |s| s.today = "2027-01-08".into()),
            ("tag", "7.0.0+cld.12", |s| s.tags.push(("v7.0.0+cld.12".into(), "other".into()))),
            ("serial", "7.0.0+cld.11", |_| ()),
            ("serial", "7.0.0+cld.1", |_| ()),
            ("serial", "7.0.0+cld.13", |_| ()),
        ]
    }

    #[test]
    fn ready_and_each_thing_that_is_wrong() {
        let cld = edition("cld").unwrap();
        assert_eq!(judge(&cld, "7.0.0+cld.12", &good(), ""), []);
        assert_eq!(judge(&edition("base").unwrap(), "7.0.0", &good(), ""), []);
        for (name, text, change) in wrong() {
            let mut seen = good();
            change(&mut seen);
            let bad = judge(&cld, text, &seen, "");
            assert!(bad.iter().any(|b| b.0 == name), "{name} {text}: {bad:?}");
            assert_ne!(judge(&cld, text, &seen, name), bad, "{name} taken out: nobody sees it");
        }
        let mut again = good(); // the same release once more, a day later
        again.tags.push(("v7.0.0+cld.12".into(), "e".into()));
        again.today = "2027-01-08".into();
        assert_eq!(judge(&cld, "7.0.0+cld.12", &again, ""), []);
        assert_eq!(next(&cld, &good()), "7.0.0+cld.12");
        assert_eq!(next(&edition("dsh").unwrap(), &good()), "7.0.0+ds.1");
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
            let bad = judge(&edition(word("edition")).unwrap(), word("version"), &seen, "");
            let want = q.get("fine") == Some(&true.into()) && q.get("changed").is_none();
            assert_eq!(bad.is_empty(), want, "{q}: {bad:?}");
        }
    }

    #[test]
    fn days() {
        assert_eq!((day(0), day(20_823), day(19_782)), ("1970-01-01".into(), "2027-01-05".into(), "2024-02-29".into()));
        assert_eq!(headings("## 5.0.0 — 2026-12-12\n## v1.1.0（2026-11-14）\n## x\n"), [("5.0.0".to_string(), Some("2026-12-12".to_string())), ("1.1.0".into(), Some("2026-11-14".into())), ("x".into(), None)]);
    }
}
