//! From the packs GitHub built to a release, and back. Each step is a command of its own and can be run again: sums (are they whole, and all of one commit?), notes, publish, back.
//! publish and back only say what they would do until --execute stands there. Nothing is ever deleted: a release that is taken back is a draft again, nobody sees it, and it can come back.
use crate::git::Repo;
use crate::make::sha;
use crate::{Edition, edition, ready};
use flate2::read::GzDecoder;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const SYSTEMS: [&str; 3] = ["windows-x64", "mac-arm64", "linux-x64"];
pub const EDITIONS: [&str; 5] = ["base", "cld", "cdx", "agy", "dsh"];

fn fail(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// The program of GitHub. DW_PACK_GH: the one of the tests.
fn gh(args: &[&str]) -> Result<String, String> {
    let program = std::env::var("DW_PACK_GH").unwrap_or_else(|_| "gh".into());
    let done = Command::new(&program).args(args).stdin(Stdio::null()).output().map_err(|e| format!("{program}: {e}"))?;
    if done.status.success() { Ok(String::from_utf8_lossy(&done.stdout).into_owned()) } else { Err(format!("gh {}: {}", args.join(" "), String::from_utf8_lossy(&done.stderr).trim())) }
}

fn gh_json(args: &[&str]) -> Result<Value, String> {
    serde_json::from_str(&gh(args)?).map_err(|e| format!("gh {}: no answer that can be read ({e})", args.join(" ")))
}

/// Did the workflow pass on this very commit? The first run that did: a later one found that out, ran nothing and has no packs.
/// GitHub's own record is asked, not a note on this computer. The number of the run, whose packs are the ones to release.
pub fn checked(slug: &str, workflow: &str, commit: &str) -> Result<Option<u64>, String> {
    let said = gh_json(&["api", &format!("repos/{slug}/actions/workflows/{workflow}/runs?head_sha={commit}&status=success&per_page=100")])?;
    let runs = said.get("workflow_runs").and_then(Value::as_array).ok_or("GitHub's answer has no runs in it: not known whether it passed")?;
    Ok(runs.iter().filter(|r| r.get("head_sha").and_then(Value::as_str) == Some(commit) && r.get("conclusion").and_then(Value::as_str) == Some("success")).filter_map(|r| r.get("id")?.as_u64()).min())
}

/// The files of an archive of ours: name below the top folder -> bytes.
fn unpack(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut all = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut all).map_err(|e| format!("cannot be unpacked: {e}"))?;
    let (mut at, mut out) = (0, BTreeMap::new());
    while let Some(head) = all.get(at..at + 512).filter(|h| h.iter().any(|b| *b != 0)) {
        let text = |r: std::ops::Range<usize>| String::from_utf8_lossy(head.get(r).unwrap_or(&[])).trim_matches(['\0', ' ']).to_string();
        let size = usize::from_str_radix(&text(124..136), 8).map_err(|_| "an archive that is broken off".to_string())?;
        let (front, name) = (text(345..500), text(0..100));
        let name = if front.is_empty() { name } else { format!("{front}/{name}") };
        let body = all.get(at + 512..at + 512 + size).ok_or("an archive that is broken off")?;
        out.insert(name.split_once('/').map_or(name.clone(), |(_, n)| n.to_string()), body.to_vec());
        at += 512 + size.next_multiple_of(512);
    }
    Ok(out)
}

/// What an archive says it is: (edition, name of the version, commits). Every file in it has to be as its own list says.
fn read_pack(bytes: &[u8]) -> Result<(String, String, String), String> {
    let files = unpack(bytes)?;
    let list = files.get("PACK").map(|b| String::from_utf8_lossy(b).into_owned()).ok_or("no PACK in it")?;
    let mut rows = list.lines().map(|l| l.split('\t').collect::<Vec<_>>());
    let Some(["pack", id, version, commits]) = rows.next().as_deref().map(|r| <[&str; 4]>::try_from(r).unwrap_or_default()) else { return Err("its PACK begins wrong".into()) };
    let (mut seen, mut whole) = (0, false);
    for row in rows {
        match row.as_slice() {
            [n, "-", "end"] => whole = *n == seen.to_string(),
            [_, want, name] if files.get(*name).is_some_and(|b| sha(b) == *want) => seen += 1,
            _ => return Err(format!("{} is not as its PACK says", row.last().unwrap_or(&"?"))),
        }
    }
    if !whole || seen + 1 != files.len() {
        return Err("its PACK and its files are not the same".into());
    }
    Ok((id.into(), version.into(), commits.into()))
}

fn below(folder: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(folder).map_err(|e| fail(folder, e))?.flatten() {
        if entry.path().is_dir() { below(&entry.path(), out)? } else { out.push(entry.path()) }
    }
    Ok(())
}

/// PACKS: the folder the packs of one run that passed came down into. OUT gets a folder for each edition: its three archives, the lines to paste, SHA256SUMS. All fifteen or none.
pub fn sums(packs: &Path, slug: &str, version: &str, commit: &str, out: &Path) -> Result<String, String> {
    ready::fits(version)?;
    checked(slug, "pack.yml", commit)?.ok_or_else(|| format!("{commit} has not passed at {slug}: nothing of it goes out"))?;
    if out.exists() {
        return Err(format!("{} is there already: give another --out", out.display()));
    }
    let mut files = Vec::new();
    below(packs, &mut files)?;
    let (mut ready, mut lines) = (Vec::new(), Vec::new());
    for id in EDITIONS {
        let edition = edition(id).ok_or("editions.json cannot be read")?;
        let mut table = String::new();
        for system in SYSTEMS {
            let top = edition.top(version, system);
            let find = |name: &str| files.iter().filter(|f| f.file_name().is_some_and(|n| n == name)).cloned().collect::<Vec<_>>();
            let archive = match find(&format!("{top}.tar.gz")).as_slice() {
                [one] => one.clone(),
                other => return Err(format!("{top}.tar.gz: {} of them in {}, one is wanted", other.len(), packs.display())),
            };
            let bytes = fs::read(&archive).map_err(|e| fail(&archive, e))?;
            let sum = sha(&bytes);
            let beside = archive.with_file_name(format!("{top}.tar.gz.sha256"));
            if fs::read_to_string(&beside).map_err(|e| fail(&beside, e))?.trim() != format!("{sum}  {top}.tar.gz") {
                return Err(format!("{top}.tar.gz is not the file it was when it was made"));
            }
            let (own, name, commits) = read_pack(&bytes).map_err(|e| format!("{top}.tar.gz: {e}"))?;
            if own != id || name != edition.name(version) || commits.split('+').next() != Some(commit) {
                return Err(format!("{top}.tar.gz is {own} {name} of {}, not {id} {version} of {commit}", commits.split('+').next().unwrap_or("?")));
            }
            let line = archive.with_file_name(format!("INSTALL-{system}.md"));
            if !fs::read_to_string(&line).map_err(|e| fail(&line, e))?.contains(&sum) {
                return Err(format!("{}: the line to paste has another hash than {top}.tar.gz", line.display()));
            }
            table += &format!("{sum}  {top}.tar.gz\n");
            ready.push((id, vec![(format!("{top}.tar.gz"), archive), (format!("INSTALL-{system}.md"), line)]));
        }
        lines.push((id, table));
    }
    for (id, of) in ready {
        let to = out.join(id);
        fs::create_dir_all(&to).map_err(|e| fail(&to, e))?;
        for (name, from) in of {
            fs::copy(&from, to.join(name)).map_err(|e| fail(&from, e))?;
        }
    }
    for (id, table) in &lines {
        fs::write(out.join(id).join("SHA256SUMS"), table).map_err(|e| fail(out, e))?;
    }
    Ok(format!("{}SUMS: OK {} archives of {} editions, all of {commit}", lines.iter().map(|l| l.1.as_str()).collect::<String>(), EDITIONS.len() * SYSTEMS.len(), EDITIONS.len()))
}

/// The part of CHANGELOG.md below the heading of VERSION (or of the version it is the first try of).
fn section(changelog: &str, version: &str) -> Option<String> {
    let base = version.split('-').next().unwrap_or(version);
    let of = |want: &str| {
        let name = |l: &str| l.strip_prefix("## ").map(|h| h.trim_start().split(['(', '（', ' ', '\t']).next().unwrap_or("").trim_start_matches('v').to_string());
        let mut lines = changelog.lines().skip_while(|l| name(l).as_deref() != Some(want));
        lines.next()?;
        Some(lines.take_while(|l| !l.starts_with("## ")).collect::<Vec<_>>().join("\n").trim().to_string()).filter(|t| !t.is_empty())
    };
    of(version).or_else(|| of(base))
}

/// Writes NOTES.md beside the archives of an edition: what is new, the lines to paste, the hashes.
pub fn notes(edition: &Edition, version: &str, repo: &Repo, rev: &str, out: &Path) -> Result<String, String> {
    ready::fits(version)?;
    let commit = repo.commit(rev)?;
    let log = repo.show(&commit, "CHANGELOG.md").ok_or("there is no CHANGELOG.md in this commit")?;
    let news = section(&log, version).ok_or_else(|| format!("CHANGELOG.md says nothing about {version}"))?;
    let at = out.join(edition.id);
    let text = |name: &str| fs::read_to_string(at.join(name)).map_err(|e| format!("{}: {e}. First: dw-pack sums", at.join(name).display()));
    let sums = text("SHA256SUMS")?;
    let mut page = format!("{news}\n\n## 安裝\n\n在專案的資料夾貼上一行。裝好後會自己試一次有沒有在擋；要退回：`dw install --undo`。\n");
    for system in SYSTEMS {
        let line = text(&format!("INSTALL-{system}.md"))?;
        page += &format!("\n### {system}\n{}", line.split_once('\n').map_or("", |(_, l)| l));
    }
    page += &format!("\n## 檔案指紋（SHA-256）\n\n```\n{sums}```\n\n五個版本都由同一個提交產生：`{commit}`\n");
    fs::write(at.join("NOTES.md"), &page).map_err(|e| fail(&at, e))?;
    Ok(format!("NOTES: OK {} ({} characters)", at.join("NOTES.md").display(), page.chars().count()))
}

/// A release GitHub has.
struct Out {
    tag: String,
    draft: bool,
    first: bool,
    latest: bool,
}

fn releases(slug: &str) -> Result<Vec<Out>, String> {
    let all = gh_json(&["release", "list", "--repo", slug, "--limit", "200", "--json", "tagName,isDraft,isPrerelease,isLatest"])?;
    let is = |r: &Value, k: &str| r.get(k).and_then(Value::as_bool).unwrap_or(false);
    let rows = all.as_array().ok_or("GitHub's answer is no list of releases")?;
    Ok(rows.iter().filter_map(|r| Some(Out { tag: r.get("tagName")?.as_str()?.to_string(), draft: is(r, "isDraft"), first: is(r, "isPrerelease"), latest: is(r, "isLatest") })).collect())
}

/// The names GitHub has for a release, each with its hash.
fn there(slug: &str, tag: &str) -> Result<BTreeMap<String, String>, String> {
    let said = gh_json(&["release", "view", tag, "--repo", slug, "--json", "assets"])?;
    Ok(said.get("assets").and_then(Value::as_array).into_iter().flatten().filter_map(|a| {
        Some((a.get("name")?.as_str()?.to_string(), a.get("digest").and_then(Value::as_str).unwrap_or("").trim_start_matches("sha256:").to_string()))
    }).collect())
}

/// Runs the steps, or only says them.
fn steps(all: &[Vec<String>], execute: bool) -> Result<String, String> {
    let mut said = String::new();
    for step in all {
        let words: Vec<&str> = step.iter().map(String::as_str).collect();
        said += &format!("{} gh {}\n", if execute { "DONE" } else { "WOULD" }, words.join(" "));
        if execute {
            gh(&words).map_err(|e| format!("{said}STOPPED {e}\nRun the same line again: it goes on from here"))?;
        }
    }
    Ok(said)
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|w| w.to_string()).collect()
}

/// A draft nobody sees, its files, a look whether GitHub has the very same bytes, and only then it is there for everybody.
pub fn publish(edition: &Edition, version: &str, target: &str, out: &Path, execute: bool) -> Result<String, String> {
    let v = ready::fits(version)?;
    let (slug, tag, at) = (edition.slug()?, format!("v{version}"), out.join(edition.id));
    let sums = fs::read_to_string(at.join("SHA256SUMS")).map_err(|e| format!("{}: {e}. First: dw-pack sums", at.display()))?;
    let mut want: BTreeMap<String, String> = sums.lines().filter_map(|l| l.split_once("  ")).map(|(s, n)| (n.to_string(), s.to_string())).collect();
    want.insert("SHA256SUMS".into(), sha(sums.as_bytes()));
    for (name, sum) in &want {
        if sha(&fs::read(at.join(name)).map_err(|e| fail(&at.join(name), e))?) != *sum {
            return Err(format!("{name} was changed since its hash was taken: nothing goes out"));
        }
    }
    if want.len() != SYSTEMS.len() + 1 {
        return Err(format!("SHA256SUMS of {} names {} archives, {} are wanted", edition.id, want.len() - 1, SYSTEMS.len()));
    }
    let notes = at.join("NOTES.md").to_string_lossy().into_owned();
    if !fs::read_to_string(&notes).is_ok_and(|t| want.iter().all(|(n, s)| n == "SHA256SUMS" || t.contains(s.as_str()))) {
        return Err("NOTES.md is missing, or is of other archives. First: dw-pack notes".into());
    }
    let has = releases(slug)?;
    let same = has.iter().find(|r| r.tag == tag);
    let others: Vec<&str> = has.iter().filter(|r| r.tag != tag && !r.draft).filter_map(|r| r.tag.strip_prefix('v')).collect();
    if let Some(why) = ready::not_above(version, &v, &others) {
        return Err(format!("{slug}: {why}"));
    }
    let whole = |has: &BTreeMap<String, String>| want.iter().all(|(n, s)| has.get(n) == Some(s));
    let mut said = String::new();
    match same {
        Some(r) if !r.draft => {
            return if whole(&there(slug, &tag)?) { Ok(format!("PUBLISH: OK {slug} {tag} is out already, with these very files")) } else {
                Err(format!("{slug} {tag} is out already with other files: a version that is out is never changed. Take the next number"))
            };
        }
        Some(_) => said += &format!("a draft of {tag} is there: it goes on from there\n"),
        None => {
            let mut first = words(&["release", "create", &tag, "--repo", slug, "--draft", "--target", target, "--title", &format!("{} {version}", edition.word("name")), "--notes-file", &notes]);
            first.extend(v.first().then(|| "--prerelease".to_string()));
            said += &steps(&[first], execute)?;
        }
    }
    let mut up = words(&["release", "upload", &tag, "--repo", slug, "--clobber"]);
    up.extend(want.keys().map(|n| at.join(n).to_string_lossy().into_owned()));
    said += &steps(&[up], execute)?;
    if execute && !whole(&there(slug, &tag)?) {
        return Err(format!("{said}GitHub does not have the same bytes: {tag} stays a draft nobody sees. Run the same line again"));
    }
    let open = words(&["release", "edit", &tag, "--repo", slug, "--draft=false", "--notes-file", &notes, if v.first() { "--prerelease" } else { "--latest" }]);
    said += &steps(&[open], execute)?;
    if execute && !releases(slug)?.iter().any(|r| r.tag == tag && !r.draft && r.first == v.first() && r.latest != v.first()) {
        return Err(format!("{said}GitHub does not show {tag} as it should: look at https://github.com/{slug}/releases"));
    }
    Ok(format!("{said}PUBLISH: {} {slug} {tag}", if execute { "OK" } else { "DRY_RUN nothing was changed;" }))
}

/// Takes a release back: the one before is the latest again first, then this one is a draft nobody sees.
pub fn back(edition: &Edition, version: &str, execute: bool) -> Result<String, String> {
    let v = ready::fits(version)?;
    let (slug, tag) = (edition.slug()?, format!("v{version}"));
    let has = releases(slug)?;
    let this = has.iter().find(|r| r.tag == tag).ok_or_else(|| format!("{slug} has no release {tag}: nothing to take back"))?;
    let before = has.iter().filter(|r| r.tag != tag && !r.draft && !r.first).filter_map(|r| Some((ready::version(r.tag.strip_prefix('v')?)?.place(), &r.tag))).filter(|(p, _)| *p < v.place()).max().map(|(_, t)| t.clone());
    let mut all = Vec::new();
    if !v.first() && let Some(old) = &before && !has.iter().any(|r| r.tag == *old && r.latest) {
        all.push(words(&["release", "edit", old, "--repo", slug, "--latest"]));
    }
    if !this.draft {
        all.push(words(&["release", "edit", &tag, "--repo", slug, "--draft=true"]));
    }
    let mut said = steps(&all, execute)?;
    if execute {
        let now = releases(slug)?;
        if now.iter().any(|r| r.tag == tag && !r.draft) || (!v.first() && before.is_some() && !now.iter().any(|r| Some(&r.tag) == before.as_ref() && r.latest)) {
            return Err(format!("{said}GitHub still shows {tag}, or not the one before: look at https://github.com/{slug}/releases"));
        }
    }
    said += &match (&before, v.first()) {
        (Some(old), false) => format!("latest: {old}\n"),
        (None, false) => "latest: none, there was no release before it\n".into(),
        _ => String::new(),
    };
    Ok(format!("{said}who has it already goes back with: dw install --undo\nBACK: {} {slug} {tag}", if execute { "OK" } else { "DRY_RUN nothing was changed;" }))
}
