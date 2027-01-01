//! A delete that can be taken back: the files get a second name in `.dw_trash` first, then the delete runs as it is written.
//! It is let through only when every file is known. What cannot be kept, or cannot be read, stops as it always did.
use crate::cmds::{find_paths, is_in, no_dups, no_redirects, top_segments};
use crate::decide::Line;
use crate::paths::{self, WINDOWS, arg_path, dirname, glob_regex, join, last, rule_path, wild};
use crate::rule::{Rule, shell_match};
use crate::tables::{CD_WORDS, LOOKS};
use crate::traced::MOVERS;
use crate::word::{Cmd, Shell, Word, command_name};
use crate::world;
use rules::{py, re};
use serde_json::{Value, json};
#[allow(unused_imports)]
use crate::host::*;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const BIN: &str = ".dw_trash";
pub const INDEX: &str = "INDEX.jsonl";
/// More files than this are not kept one by one; the delete stops.
pub const MOST_FILES: usize = 20_000;
/// Where a second name cannot be given, the files are copied, up to this many bytes.
const MOST_COPIED: u64 = 200 * 1024 * 1024;
const TIME: Duration = Duration::from_secs(10);

/// Made again by themselves.
const CACHES: &[&str] = &["**/__pycache__/**", "**/.pytest_cache/**", "**/.mypy_cache/**", "**/.ruff_cache/**", "**/node_modules/.cache/**"];
const PERSONAL: &[&str] = &["desktop", "documents", "downloads", "pictures", "music", "videos", "movies", "onedrive", "dropbox", "google drive", "library"];
const SYSTEM: &[&str] = &["users", "home", "root", "windows", "program files", "program files (x86)", "programdata", "$recycle.bin", "system volume information", "recovery"];
/// Reports, orders and hand-offs: what the work is proved by.
const RECORD: &str = r"^(?:resume|report|task_report|wo-|review|handoff|delivery|manifest).*\.(?:md|json|txt)$|manifest\.json$";
/// Words after which what stands on the disk now is not what the delete meets.
const LINKERS: &[&str] = &["ln", "link", "mklink", "junction", "subst", "mount", "umount", "rsync", "robocopy", "new-psdrive", "chroot"];
const UNSEEN: &[&str] = &[".", "source", "eval", "iex", "invoke-expression", "&", "alias", "set-alias", "function", "shopt"];
const LOOPS: &[&str] = &["for", "while", "until", "foreach", "foreach-object", "%"];
/// Options of Remove-Item: 2 its value is a place, 1 it has a value, 0 it has none.
const PS_OPTIONS: &[(&str, u8)] = &[
    ("path", 2), ("pspath", 2), ("literalpath", 2), ("lp", 2), ("filter", 1), ("include", 1), ("exclude", 1), ("recurse", 0), ("force", 0),
    ("whatif", 0), ("wi", 0), ("confirm", 0), ("cf", 0), ("verbose", 0), ("vb", 0), ("erroraction", 1), ("ea", 1), ("warningaction", 1), ("wa", 1),
];

/// Why a delete stops: a name for it, and which file.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub code: &'static str,
    pub what: String,
}

fn stop<T>(code: &'static str, what: &str) -> Result<T, Stop> {
    Err(Stop { code, what: last(what.trim_end_matches('/')).to_owned() })
}

/// One file or folder that goes, and where its second name will stand.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub from: String,
    pub root: String,
    pub files: usize,
    pub size: u64,
}

/// What the project says about its places.
#[derive(Default, Debug)]
pub struct Places {
    pub project: Option<String>,
    temp: String,
    home: String,
    evidence: Vec<String>,
    forbidden: bool,
}

fn path_of(p: &Path) -> String {
    rule_path(&p.to_string_lossy(), None).trim_end_matches('/').to_owned()
}

fn under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|r| r.is_empty() || r.starts_with('/') || folder.ends_with('/'))
}

impl Places {
    /// A settings file that is there but cannot be read forbids: what it says about deletes is not known.
    pub fn read(project: Option<&std::path::Path>) -> Places {
        let project = project.map(|p| PathBuf::from(p.to_string_lossy().into_owned()));
        let project = project.as_deref();
        let mut out = Places { project: project.map(path_of), temp: path_of(&temp_dir()), home: path_of(Path::new(&world::home_dir())), ..Places::default() };
        let Some(project) = project else { return out };
        for file in [project.join("DIRECTOR").join("director_work.json"), project.join("director_work.json")] {
            let Ok(raw) = fs::read(&file) else {
                out.forbidden |= file.exists();
                continue;
            };
            let Ok(all) = serde_json::from_slice::<Value>(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw)) else {
                out.forbidden = true;
                continue;
            };
            let rows = all["project_rules"].as_array();
            out.forbidden |= rows.into_iter().flatten().any(|r| r["rule"] == "own_scratch" && r["use"].as_str().is_some_and(|u| u.trim().eq_ignore_ascii_case("off")));
            let base = file.parent().map(|p| p.to_string_lossy().into_owned());
            out.evidence.extend(all["temp"]["evidence"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|p| rule_path(p, base.as_deref()).trim_end_matches('/').to_owned()));
        }
        out
    }

    /// The folder whose bin keeps `full`; none: why not.
    fn root(&self, full: &str) -> Result<String, Stop> {
        let parts: Vec<&str> = full.split('/').collect();
        if parts.contains(&BIN) {
            return stop("delete.from_bin", full);
        }
        if parts.iter().any(|p| is_in(&[".git", ".claude", ".codex", ".gemini", ".dsh", "director", ".dw_state"], &p.to_lowercase())) {
            return stop("delete.record", full);
        }
        if self.evidence.iter().any(|e| under(full, e) || under(e, full)) {
            return stop("delete.evidence", full);
        }
        let owner = world::git_folders(&dirname(full)).0.map(|t| rule_path(&t, None).trim_end_matches('/').to_owned());
        if let Some(project) = self.project.as_ref().filter(|p| under(full, p)) {
            return match owner {
                _ if full == project => stop("delete.too_wide", full),
                Some(o) if o != *project && under(&o, project) => stop("delete.other_repository", full),
                _ => Ok(project.clone()),
            };
        }
        if owner.is_some() {
            return stop("delete.other_repository", full);
        }
        if under(full, &self.temp) {
            return if full == self.temp { stop("delete.too_wide", full) } else { Ok(self.temp.clone()) };
        }
        // a folder of the drive itself that is nobody's: work put beside the project
        let spare = WINDOWS && parts.len() > 2 && !under(full, &self.home) && !parts.get(1).is_some_and(|p| is_in(PERSONAL, p) || is_in(SYSTEM, p));
        if !spare || [&self.project, &Some(self.home.clone())].into_iter().flatten().any(|p| under(p, full)) {
            return stop("delete.outside", full);
        }
        let root = parts.get(..2).unwrap_or(&[]).join("/");
        let mut up = dirname(full);
        while under(&up, &root) {
            if ["DIRECTOR", "director_work.json", ".claude"].iter().any(|n| paths::exists(&join(&up, n))) {
                return stop("delete.other_project", full);
            }
            up = dirname(&up);
        }
        Ok(root)
    }
}

fn is_cache(full: &str, home: &str) -> bool {
    CACHES.iter().any(|g| glob_regex(g, home).is_some_and(|r| r.is(full) || r.is(&format!("{full}/x"))))
}

/// Where the deletes of a line work from; None: not known.
fn folder(line: &Line, cwd: &str) -> Option<String> {
    let cds: Vec<(usize, Vec<&Word>)> = line.cmds.iter().enumerate().filter(|(_, c)| is_in(CD_WORDS, &c.name.to_lowercase())).map(|(k, c)| (k, c.rest.iter().filter(|w| !w.starts_with('-')).collect())).collect();
    match cds.as_slice() {
        [] => Some(cwd.to_owned()),
        [(0, to)] => {
            let [to] = to.as_slice() else { return None };
            let to = named(to, line.shell, cwd)?;
            let text = no_dups(&line.text);
            let pieces: Vec<_> = top_segments(&text, line.shell).into_iter().filter(|(_, t)| !t.trim().is_empty()).collect();
            let (first, next) = (pieces.first()?, pieces.get(1).map_or("", |p| p.0));
            let plain = py::split(first.1).first().is_some_and(|w| is_in(CD_WORDS, &w.to_lowercase())) && !matches!(first.0, "(" | "{") && !matches!(next, "|" | "&" | "||");
            (plain && paths::is_dir(&to)).then_some(to)
        }
        _ => None,
    }
}

/// The full name a word stands for, links above it followed; None: not known. Wildcards stay.
fn named(word: &Word, shell: Shell, base: &str) -> Option<String> {
    let text = word.s.as_str();
    if word.unknown || word.alts.iter().any(|a| a != text) || text.trim().is_empty() || text.contains(['[', '{', '}', '<', '>', '|', '\n', '"', '\'']) {
        return None;
    }
    let mut text = text.to_owned();
    if !word.plain {
        // names of the environment: only the ones that are the same in every shell
        text = re!(r"(?i)\$env:(?:TEMP|TMP)(?!\w)|%(?:TEMP|TMP)%|\$(?:TEMP|TMP|TMPDIR)(?!\w)").sub(&text, |_| world::env("TEMP").unwrap_or_else(|| "$".into()));
        if text.contains(['$', '%', '`']) && !re!(r"(?i)(?:\$HOME|\$env:USERPROFILE)(?=[/\\])[^$%`]*").is(&text) {
            return None;
        }
    }
    if WINDOWS && shell == Shell::Bash && text.starts_with('/') {
        if let Some(rest) = text.strip_prefix("/tmp/") {
            text = join(&temp_dir().to_string_lossy(), rest);
        } else if !re!(r"/[A-Za-z]/.*").is(&text) {
            return None;
        }
    }
    let cut = text.trim_end_matches(['/', '\\']);
    if cut.is_empty() || cut.ends_with(':') || matches!(last(&cut.replace('\\', "/")), "." | "..") {
        return None;
    }
    let (up, name) = cut.rsplit_once(|c| c == '/' || (WINDOWS || shell != Shell::Bash) && c == '\\').unwrap_or((".", cut));
    if wild(up) || WINDOWS && name.contains(':') {
        return None;
    }
    let up = if word.plain { rule_path(&format!("./{up}"), Some(base)) } else { arg_path(if up.is_empty() { "/" } else { up }, Some(base)) };
    Some(format!("{}/{}", up.trim_end_matches('/'), if WINDOWS { name.to_lowercase() } else { name.to_owned() }))
}

/// The words of one delete that name places. None: it cannot be read.
fn words(c: &Cmd) -> Option<Vec<Word>> {
    let rest = no_redirects(&c.rest);
    if c.name == "find" {
        return (!rest.iter().any(|w| is_in(&["-L", "-H", "-follow", "-files0-from"], w))).then(|| find_paths(&rest));
    }
    if !matches!(c.name.as_str(), "rm" | "rmdir" | "rd" | "del" | "erase" | "unlink" | "remove-item" | "ri") {
        return None; // `shred` and the like leave nothing to keep
    }
    if c.rest.cmd && matches!(c.name.as_str(), "del" | "erase") && rest.iter().any(|w| w.to_lowercase().starts_with("/s")) {
        return None; // below every folder
    }
    let (mut out, mut i) = (vec![], 0);
    let ps = c.rest.ps || matches!(c.name.as_str(), "remove-item" | "ri");
    let mut ended = false;
    while let Some(w) = rest.get(i) {
        i += 1;
        if ended || !w.starts_with('-') || ps && w.quoted {
            if c.rest.cmd && re!("/[A-Za-z]").is(w) {
                continue;
            }
            if ps && w.contains(',') {
                let parts: Vec<&str> = w.split(',').collect();
                if w.quoted || parts.iter().any(|p| p.trim().is_empty()) {
                    return None;
                }
                out.extend(parts.into_iter().map(|p| Word::from(p.trim())));
            } else if ps && (w.starts_with('@') || w.contains(['(', ')'])) {
                return None;
            } else {
                out.push(w.clone());
            }
        } else if !ps {
            ended = *w == "--";
            if w.starts_with("--files0-from") {
                return None;
            }
        } else if !(c.name == "rm" && re!("-[rRfdvI]{1,5}").is(w)) {
            let (key, value) = w.s.get(1..)?.split_once(':').map_or((w.s.get(1..)?, None), |(k, v)| (k, Some(v)));
            let key = key.to_lowercase();
            let exact = PS_OPTIONS.iter().find(|o| o.0 == key);
            let mut close = PS_OPTIONS.iter().filter(|o| o.0.len() > 2 && o.0.starts_with(&key));
            let option = exact.or_else(|| close.next().filter(|_| close.next().is_none()))?;
            if option.1 == 0 {
                continue;
            }
            let value = value.map(Word::from).or_else(|| {
                i += 1;
                rest.get(i - 1).cloned()
            })?;
            if value.contains(',') || value.starts_with(['-', '@', '(']) {
                return None;
            }
            out.extend((option.1 == 2).then_some(value));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// What a line takes away, all of it known, and nothing in it that must stay.
pub fn plan(line: &Line, rule: &Rule, cwd: &str, home: &str, places: &Places) -> Result<Vec<Take>, Stop> {
    let takes = |c: &Cmd| rule.shells().any(|m| shell_match(m, &c.name, &c.rest, Some(cwd), home));
    let hidden = match line.shell {
        Shell::Bash => re!(r"(?i)\$\(|`|<\(|<<|\bxargs\b|\bparallel\b|\bread\b|\bmapfile\b|\breadarray\b"),
        _ => re!(r"(?i)\(|@['\x22]|\bxargs\b|\|\s*(?:remove-item|ri|rm|del|erase|rd)\b"),
    };
    let text = no_dups(&line.text);
    if line.unresolved.is_some() || hidden.has(&text) {
        return stop("delete.target_unknown", "");
    }
    if places.forbidden {
        return stop("delete.project_forbids", "");
    }
    // each delete stands by itself, not inside another program (`ssh`, `docker exec`, `sudo`, `bash -c`)
    let firsts: Vec<String> = top_segments(&text, line.shell).iter().filter_map(|(_, t)| py::split(t).first().map(|w| command_name(w))).collect();
    let deletes: Vec<&Cmd> = line.cmds.iter().filter(|c| takes(c)).collect();
    if deletes.is_empty() || deletes.iter().any(|d| firsts.iter().filter(|f| **f == d.name).count() != line.cmds.iter().filter(|c| c.name == d.name).count()) {
        return stop("delete.inside_another", "");
    }
    if firsts.iter().any(|f| is_in(UNSEEN, f)) || line.cmds.iter().any(|c| is_in(UNSEEN, &c.name)) {
        return stop("delete.target_unknown", "");
    }
    let Some(base) = folder(line, cwd) else { return stop("delete.folder_unknown", "") };
    let loops = firsts.iter().any(|f| is_in(LOOPS, f)) || line.cmds.iter().any(|c| is_in(LOOPS, &c.name));
    let linked = |c: &Cmd| is_in(MOVERS, &c.name) || is_in(LINKERS, &c.name) || matches!(c.name.as_str(), "new-item" | "ni") && c.rest.iter().any(|w| re!(r"(?i)-(?:it.*|ty.*)|.*(?:link|junction).*").is(w));
    let (mut out, mut quiet, end) = (Vec::<Take>::new(), true, Instant::now() + TIME);
    for (k, c) in line.cmds.iter().enumerate() {
        if !takes(c) {
            quiet &= is_in(LOOKS, &c.name.to_lowercase()) || is_in(CD_WORDS, &c.name.to_lowercase());
            continue;
        }
        if line.cmds.get(..if loops { line.cmds.len() } else { k }).unwrap_or(&[]).iter().any(linked) {
            return stop("delete.after_move", "");
        }
        for word in words(c).ok_or(Stop { code: "delete.target_unknown", what: String::new() })? {
            let Some(full) = named(&word, line.shell, &base) else { return stop("delete.target_unknown", &word) };
            let found = if wild(last(&full)) { paths::glob(&full, true, MOST_FILES) } else { vec![full.clone()] };
            if found.is_empty() && !quiet {
                return stop("delete.not_there_yet", &full);
            }
            for one in found {
                match weigh(&one, places, end)? {
                    Some(_) if out.iter().any(|t| under(&one, &t.from)) => {}
                    Some(take) => out.push(take),
                    None if !quiet && !paths::exists(&one) => return stop("delete.not_there_yet", &one),
                    None => {}
                }
            }
        }
    }
    Ok(out)
}

/// None: nothing is lost (not there, empty, a cache, in the temp folder of the machine).
fn weigh(full: &str, places: &Places, end: Instant) -> Result<Option<Take>, Stop> {
    let Ok(info) = fs::symlink_metadata(full) else { return Ok(None) };
    if paths::is_reparse(full) {
        return stop("delete.link", full);
    }
    if is_cache(full, &places.home) && !full.contains("/.git/") {
        return Ok(None);
    }
    let root = places.root(full)?;
    if re!(RECORD, rules::re::I).has(last(full)) {
        return stop("delete.record", full);
    }
    if root == places.temp && !full.contains("/scratchpad/") {
        return Ok(None);
    }
    let (mut files, mut size, mut rows) = (0, 0, vec![PathBuf::from(full)]);
    if info.is_file() {
        (files, size, rows) = (usize::from(info.len() > 0), info.len(), vec![]);
    }
    while let Some(row) = rows.pop() {
        let Ok(list) = fs::read_dir(&row) else { return stop("delete.cannot_look", full) };
        for one in list {
            let Ok(one) = one else { return stop("delete.cannot_look", full) };
            let (at, name) = (one.path(), one.file_name().to_string_lossy().into_owned());
            if name.eq_ignore_ascii_case(".git") {
                return stop("delete.repository_inside", full);
            }
            if paths::is_reparse(&at.to_string_lossy()) {
                return stop("delete.link", full);
            }
            let Ok(info) = one.metadata() else { return stop("delete.cannot_look", full) };
            if info.is_dir() {
                rows.push(at);
                continue;
            }
            if re!(RECORD, rules::re::I).has(&name) && !at.to_string_lossy().contains("node_modules") {
                return stop("delete.record_inside", full);
            }
            files += 1;
            size += info.len();
            if files > MOST_FILES || Instant::now() > end {
                return stop("delete.too_many", full);
            }
        }
    }
    Ok((files > 0).then(|| Take { from: full.to_owned(), root, files, size }))
}

/// A kept file or folder: where it stood and where it stands now.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub from: String,
    pub bin: String,
    pub files: usize,
    pub size: u64,
}

/// Gives everything a second name. Nothing is moved, so the delete runs as written; if it does not run, nothing has changed.
pub fn keep(takes: &[Take]) -> Result<Vec<Kept>, Stop> {
    let mut out = vec![];
    for take in takes {
        match keep_one(take) {
            Ok(kept) => out.push(kept),
            Err(why) => return Err(Stop { code: "delete.not_kept", what: format!("{}: {why}", last(&take.from)) }),
        }
    }
    Ok(out)
}

fn keep_one(take: &Take) -> std::io::Result<Kept> {
    let base = Path::new(&take.root).join(BIN);
    fs::create_dir_all(&base)?;
    let ignore = base.join(".gitignore");
    if !ignore.exists() {
        fs::write(&ignore, "*\n")?;
    }
    let stamp = stamp(SystemTime::now());
    let folder = (1..).map(|n| base.join(format!("{}-{n}", stamp.0))).find_map(|f| match fs::create_dir(&f) {
        Ok(()) => Some(Ok(f)),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
        Err(e) => Some(Err(e)),
    }).ok_or(std::io::ErrorKind::AlreadyExists)??;
    // the name as it stands on the disk, not in small letters
    let from = fs::canonicalize(&take.from)?;
    let to = folder.join(from.file_name().ok_or(std::io::ErrorKind::InvalidInput)?);
    let mut copied = 0;
    if let Err(e) = twin(&from, &to, &mut copied) {
        let _ = fs::remove_dir_all(&folder); // only what this call put there
        return Err(e);
    }
    let shown = |p: &Path| p.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
    let row = json!({"at": stamp.1, "how": "dw_trash", "original": shown(&from), "stored": shown(&to), "size": take.size, "files": take.files});
    let mut line = row.to_string().into_bytes();
    line.push(b'\n');
    #[cfg(target_arch = "wasm32")]
    fs::append(base.join(INDEX), &line)?;
    #[cfg(not(target_arch = "wasm32"))]
    std::io::Write::write_all(&mut fs::OpenOptions::new().create(true).append(true).open(base.join(INDEX))?, &line)?;
    Ok(Kept { from: take.from.clone(), bin: path_of(&to), files: take.files, size: take.size })
}

fn twin(from: &Path, to: &Path, copied: &mut u64) -> std::io::Result<()> {
    if !fs::symlink_metadata(from)?.is_dir() {
        if fs::hard_link(from, to).is_ok() {
            return Ok(());
        }
        *copied += fs::symlink_metadata(from)?.len();
        if *copied > MOST_COPIED {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir(to)?;
    for one in fs::read_dir(from)? {
        let one = one?;
        twin(&one.path(), &to.join(one.file_name()), copied)?;
    }
    Ok(())
}

/// Puts the latest kept copy of `original` back. Never over something that is there.
pub fn restore(root: &str, original: &str) -> Result<String, Stop> {
    let want = rule_path(original, None);
    let Ok(rows) = fs::read_to_string(Path::new(root).join(BIN).join(INDEX)) else { return stop("bin.cannot_read", root) };
    let found = rows.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|r| r["original"].as_str().is_some_and(|o| rule_path(o, None) == want)).filter_map(|r| r["stored"].as_str().filter(|s| paths::exists(s)).map(|s| (s.to_owned(), r["original"].as_str().unwrap_or("").to_owned()))).next_back();
    let Some((stored, original)) = found else { return stop("bin.not_found", original) };
    if paths::exists(&original) {
        return stop("bin.in_the_way", &original);
    }
    let put = fs::create_dir_all(dirname(&original)).and_then(|()| fs::rename(&stored, &original));
    put.map(|()| original.clone()).map_err(|e| Stop { code: "bin.not_restored", what: format!("{}: {e}", last(&original)) })
}

/// The time, as a folder name and as text.
fn stamp(now: SystemTime) -> (String, String) {
    let s = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (day, t) = (s / 86_400, s % 86_400);
    // civil date from days (proleptic Gregorian)
    let z = day + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let (y, h, mi, s) = (yoe + era * 400 + u64::from(m <= 2), t / 3_600, t / 60 % 60, t % 60);
    (format!("{y:04}{m:02}{d:02}T{h:02}{mi:02}{s:02}Z"), format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}+00:00"))
}
